//! Stopping the programs a tool started when the tool itself is stopped.
//!
//! A program that is killed or interrupted ends without running its destructors, and a child it
//! started in its own process group does not get a terminal's interrupt either, so the child runs
//! on: a compiler stuck in a loop keeps allocating after `jacket test` is gone. [`install`] makes
//! the tool take its children with it, whichever command started them:
//!
//! - On Unix the tool leads a process group of its own (it makes one unless it already leads one
//!   or is the terminal's foreground job, whose interrupts already reach its children), so what it
//!   starts inherits the group. `SIGINT`, `SIGTERM` and `SIGHUP` stop that group and every group
//!   [`track`] recorded, then end the tool with the status a signal gives.
//! - On Windows the tool joins a job object that kills its members when the last handle closes,
//!   which happens however the tool ends, including from Task Manager. Ctrl+C, Ctrl+Break and a
//!   closing console end the tool, and with it the job.
//!
//! A tool in the middle of a change it has to complete or undo holds [`finish_first`]: the first
//! interrupt then waits for it, and a second one does not.
//!
//! ```no_run
//! jaic_toolchain::stop_with_parent::install();
//! let child = std::process::Command::new("sleep")
//!     .arg("60")
//!     .spawn()
//!     .unwrap();
//! jaic_toolchain::stop_with_parent::track(child.id());
//! ```

/// Makes this process take the programs it starts with it when it is stopped. Call it once, first
/// thing in `main`; later calls do nothing.
pub fn install() {
    imp::install();
}

/// Whether a signal is stopping this process. A child that ended just now was most likely
/// stopped by the same interrupt, so what it left is not a failure to report. Always false on
/// Windows, where the process ends at once.
pub fn stopping() -> bool {
    imp::stopping()
}

/// Records process `pid`, a child of this process that leads its own process group, so that its
/// group is stopped with this process on Unix (a program in a group of its own is not found by
/// its parent alone once the parent between them has gone). Windows needs nothing.
pub fn track(pid: u32) {
    install();
    imp::track(pid);
}

/// Puts off the end of this process by an interrupt while the value lives: the programs it runs
/// get a terminal's interrupt and fail, the tool undoes what it had changed, and dropping the
/// value then ends the process as the signal would have. A second interrupt ends it at once.
#[must_use]
pub fn finish_first() -> FinishFirst {
    install();
    imp::hold();
    FinishFirst(())
}

/// The guard [`finish_first`] returns.
#[derive(Debug)]
pub struct FinishFirst(());

impl Drop for FinishFirst {
    fn drop(&mut self) {
        imp::release();
    }
}

#[cfg(unix)]
#[allow(unsafe_code)]
mod imp {
    use std::os::raw::{c_int, c_void};
    use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
    use std::sync::{Mutex, Once, PoisonError};
    use std::time::{Duration, Instant};

    const SIGHUP: c_int = 1;
    const SIGINT: c_int = 2;
    const SIGKILL: c_int = 9;
    const SIGTERM: c_int = 15;
    const WNOHANG: c_int = 1;

    unsafe extern "C" {
        fn signal(sig: c_int, handler: extern "C" fn(c_int)) -> usize;
        fn pipe(fds: *mut c_int) -> c_int;
        fn read(fd: c_int, buf: *mut c_void, len: usize) -> isize;
        fn write(fd: c_int, buf: *const c_void, len: usize) -> isize;
        fn kill(pid: c_int, sig: c_int) -> c_int;
        fn waitpid(pid: c_int, status: *mut c_int, options: c_int) -> c_int;
        fn getpid() -> c_int;
        fn getpgrp() -> c_int;
        fn setpgid(pid: c_int, pgid: c_int) -> c_int;
        fn tcgetpgrp(fd: c_int) -> c_int;
        fn _exit(code: c_int) -> !;
    }

    static CHILDREN: Mutex<Vec<u32>> = Mutex::new(Vec::new());
    static WAKE: AtomicI32 = AtomicI32::new(-1);
    static LEADER: AtomicBool = AtomicBool::new(false);
    static HELD: AtomicUsize = AtomicUsize::new(0);
    static SIGNALS: AtomicUsize = AtomicUsize::new(0);
    static INSTALL: Once = Once::new();

    pub(super) fn stopping() -> bool {
        SIGNALS.load(Ordering::SeqCst) > 0
    }

    /// Runs in the signal: it only writes the number to the pipe the stopping thread reads.
    extern "C" fn on_signal(sig: c_int) {
        let fd = WAKE.load(Ordering::Relaxed);
        let byte = sig as u8;

        SIGNALS.fetch_add(1, Ordering::SeqCst);

        // SAFETY: `write` is async-signal-safe and `byte` outlives the call.
        unsafe {
            write(fd, (&raw const byte).cast(), 1);
        }
    }

    pub(super) fn install() {
        INSTALL.call_once(install_handlers);
    }

    pub(super) fn hold() {
        HELD.fetch_add(1, Ordering::SeqCst);
    }

    pub(super) fn release() {
        if HELD.fetch_sub(1, Ordering::SeqCst) == 1 && SIGNALS.load(Ordering::SeqCst) > 0 {
            // The interrupt that waited ends the process now, with its status.
            loop {
                std::thread::park();
            }
        }
    }

    pub(super) fn track(pid: u32) {
        CHILDREN
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(pid);
    }

    fn install_handlers() {
        let mut fds = [0 as c_int; 2];

        // SAFETY: `fds` has room for the two descriptors `pipe` writes.
        if unsafe { pipe(fds.as_mut_ptr()) } != 0 {
            return;
        }

        WAKE.store(fds[1], Ordering::Relaxed);

        // SAFETY: these calls only read or set this process's own group.
        unsafe {
            let group = getpgrp();

            // A process that leads no group and is not the terminal's foreground job gets a
            // group of its own. In the foreground a terminal's interrupt reaches the children
            // already, and leaving the group keeps job control as the shell set it up.
            if group != getpid() && tcgetpgrp(0) != group {
                setpgid(0, 0);
            }

            LEADER.store(getpgrp() == getpid(), Ordering::Relaxed);
        }

        let spawned = std::thread::Builder::new()
            .name("stop-children".into())
            .spawn(move || stop_when_signalled(fds[0]));

        if spawned.is_err() {
            return;
        }

        for sig in [SIGHUP, SIGINT, SIGTERM] {
            // SAFETY: the handler only calls `write`.
            unsafe {
                signal(sig, on_signal);
            }
        }
    }

    /// Waits for a signal, stops what this process started, and ends the process.
    fn stop_when_signalled(fd: c_int) {
        let mut byte = 0u8;

        // SAFETY: reads one byte into `byte`.
        while unsafe { read(fd, (&raw mut byte).cast(), 1) } != 1 {}

        while HELD.load(Ordering::SeqCst) > 0 && SIGNALS.load(Ordering::SeqCst) < 2 {
            std::thread::sleep(Duration::from_millis(10));
        }

        let children = CHILDREN.lock().unwrap_or_else(PoisonError::into_inner);

        for &pid in children.iter() {
            let pid = pid as c_int;

            // A child that was waited for is no longer ours: its number may name another program.
            // SAFETY: `waitpid` with `WNOHANG` and no status only asks whether `pid` still runs.
            if unsafe { waitpid(pid, std::ptr::null_mut(), WNOHANG) } == 0 {
                // SAFETY: signals the child's group, and the child itself when it leads none.
                unsafe {
                    kill(-pid, SIGKILL);
                    kill(pid, SIGKILL);
                }
            }
        }

        if LEADER.load(Ordering::Relaxed) {
            // This process ignores the `SIGTERM` it sends itself: its handler only writes the
            // pipe. What does not end by it is killed, together with this process, after a pause.
            // SAFETY: signals the group this process leads.
            unsafe {
                kill(0, SIGTERM);
            }

            let deadline = Instant::now() + Duration::from_secs(2);

            let mut gone = false;

            while Instant::now() < deadline {
                // SAFETY: reaps one of this process's own children; below zero none is left.
                match unsafe { waitpid(-1, std::ptr::null_mut(), WNOHANG) } {
                    0 => std::thread::sleep(Duration::from_millis(10)),
                    1.. => {}
                    _ => {
                        gone = true;
                        break;
                    }
                }
            }

            if !gone {
                // SAFETY: kills the stragglers, and this process with them.
                unsafe {
                    kill(0, SIGKILL);
                }
            }
        }

        // SAFETY: ends the process at once, as the signal would have.
        unsafe { _exit(128 + c_int::from(byte)) }
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod imp {
    use std::mem::{size_of, zeroed};
    use std::sync::Once;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use windows_sys::Win32::Foundation::{FALSE, TRUE};
    use windows_sys::Win32::System::Console::{
        CTRL_BREAK_EVENT, CTRL_C_EVENT, CTRL_CLOSE_EVENT, CTRL_LOGOFF_EVENT, CTRL_SHUTDOWN_EVENT,
        SetConsoleCtrlHandler,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };
    use windows_sys::Win32::System::Threading::{ExitProcess, GetCurrentProcess};
    use windows_sys::core::BOOL;

    /// `STATUS_CONTROL_C_EXIT`: how a process ends that an interrupt stopped.
    const INTERRUPTED: u32 = 0xC000_013A;

    static INSTALL: Once = Once::new();
    static HELD: AtomicUsize = AtomicUsize::new(0);
    static INTERRUPTS: AtomicUsize = AtomicUsize::new(0);

    pub(super) fn hold() {
        HELD.fetch_add(1, Ordering::SeqCst);
    }

    pub(super) fn release() {
        if HELD.fetch_sub(1, Ordering::SeqCst) == 1 && INTERRUPTS.load(Ordering::SeqCst) > 0 {
            // SAFETY: ends the process, as the interrupt that waited would have.
            unsafe { ExitProcess(INTERRUPTED) }
        }
    }

    pub(super) fn install() {
        INSTALL.call_once(|| {
            // SAFETY: plain calls with a zeroed information record of the size they are told. The
            // job's handle is never closed: it closes when this process ends, killing the members.
            unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());

                if !job.is_null() {
                    let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();

                    info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;

                    if SetInformationJobObject(
                        job,
                        JobObjectExtendedLimitInformation,
                        (&raw const info).cast(),
                        size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                    ) != FALSE
                    {
                        AssignProcessToJobObject(job, GetCurrentProcess());
                    }
                }

                SetConsoleCtrlHandler(Some(on_console_event), TRUE);
            }
        });
    }

    pub(super) fn track(_pid: u32) {
    }

    pub(super) fn stopping() -> bool {
        false
    }

    /// Ends the process, which closes the job and so kills every program it started.
    unsafe extern "system" fn on_console_event(kind: u32) -> BOOL {
        // The first Ctrl+C waits for a change in progress; the second does not.
        if matches!(kind, CTRL_C_EVENT | CTRL_BREAK_EVENT)
            && HELD.load(Ordering::SeqCst) > 0
            && INTERRUPTS.fetch_add(1, Ordering::SeqCst) == 0
        {
            return TRUE;
        }

        match kind {
            CTRL_C_EVENT | CTRL_BREAK_EVENT | CTRL_CLOSE_EVENT | CTRL_LOGOFF_EVENT
            | CTRL_SHUTDOWN_EVENT => {
                // SAFETY: ends the process.
                unsafe { ExitProcess(INTERRUPTED) }
            }
            _ => FALSE,
        }
    }
}
