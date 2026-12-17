//! Terminal output of the program, on Unix: while a live status is up, file descriptors 1 and 2
//! point at pseudo-terminals and a relay thread copies what is written there to the real
//! terminal. A pseudo-terminal keeps `isatty` true, so colours survive for compile-time code and
//! for every child it starts.
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd, RawFd};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fs::{Mode, OFlags};
use rustix::io::{Errno, FdFlags};
use rustix::termios::{LocalModes, OptionalActions, OutputModes, Winsize};

use super::Forward;

/// Output is being relayed.
static ACTIVE: AtomicBool = AtomicBool::new(false);

/// What [`release_now`] needs, as raw descriptors: the controller side and real terminal of each
/// relayed stream, and the saved standard output and error. `-1` is none.
const MAX_STREAMS: usize = 2;
static MASTERS: [AtomicI32; MAX_STREAMS] = [const { AtomicI32::new(-1) }; MAX_STREAMS];
static REALS: [AtomicI32; MAX_STREAMS] = [const { AtomicI32::new(-1) }; MAX_STREAMS];
static SAVED_OUT: AtomicI32 = AtomicI32::new(-1);
static SAVED_ERR: AtomicI32 = AtomicI32::new(-1);

/// One write to the real terminal at a time, so a status line and relayed output never mix
/// inside a line.
static WRITING: Mutex<()> = Mutex::new(());

/// How long the relay waits for output before it looks at the terminal's size again.
const WAKE: Timespec = Timespec {
    tv_sec: 0,
    tv_nsec: 100_000_000,
};

/// How long a release waits for the relay to hand over what it has read.
const FLUSH_LIMIT: Duration = Duration::from_secs(2);

/// A stream the program writes to, as the relay sees it.
struct Stream {
    /// The controller side of its pseudo-terminal.
    master: OwnedFd,
    /// The saved descriptor of the real terminal it is for.
    real: RawFd,
    /// The size of the real terminal last given to the pseudo-terminal.
    size: Option<Winsize>,
    /// Every slave side is closed: nothing more comes.
    dead: bool,
}

struct Capture {
    /// Kept open so the real descriptors come back at the end.
    saved_out: Option<OwnedFd>,
    saved_err: OwnedFd,
    wake: OwnedFd,
    relay: JoinHandle<()>,
}

static STATE: Mutex<Option<Capture>> = Mutex::new(None);

fn state() -> std::sync::MutexGuard<'static, Option<Capture>> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether the program's standard output and error are being relayed.
pub(crate) fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

/// The device `fd` is, when it is a terminal.
fn terminal_device(fd: BorrowedFd<'_>) -> Option<rustix::fs::Dev> {
    if !rustix::termios::isatty(fd) {
        return None;
    }

    rustix::fs::fstat(fd).ok().map(|stat| stat.st_rdev)
}

/// A pseudo-terminal that writes bytes out as they come (the real terminal does the output
/// processing) and has the size of `real`. Returns its controller and its slave side.
fn open_pty(real: BorrowedFd<'_>) -> rustix::io::Result<(OwnedFd, OwnedFd)> {
    use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};

    let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY)?;

    rustix::io::fcntl_setfd(&master, FdFlags::CLOEXEC)?;
    grantpt(&master)?;
    unlockpt(&master)?;
    let name = ptsname(&master, Vec::new())?;
    let slave = rustix::fs::open(
        name.as_c_str(),
        OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    let mut modes = rustix::termios::tcgetattr(&slave)?;

    modes.output_modes.remove(OutputModes::OPOST);
    modes.local_modes.remove(LocalModes::ECHO);
    rustix::termios::tcsetattr(&slave, OptionalActions::Now, &modes)?;

    if let Ok(size) = rustix::termios::tcgetwinsize(real) {
        let _ = rustix::termios::tcsetwinsize(&slave, size);
    }

    Ok((master, slave))
}

/// Points standard output and error at pseudo-terminals, for each that is a terminal, and starts
/// the relay that hands their output to `forward`. `Ok(false)`: standard error is not a
/// terminal, so there is nothing to do.
pub(crate) fn install(forward: Forward) -> rustix::io::Result<bool> {
    let mut state = state();

    if state.is_some() {
        return Ok(true);
    }

    let (out, err) = (rustix::stdio::stdout(), rustix::stdio::stderr());

    let Some(err_device) = terminal_device(err) else {
        return Ok(false);
    };
    let out_device = terminal_device(out);
    // Both on one terminal share a pseudo-terminal, so their lines keep their order.
    let shared = out_device == Some(err_device);
    let separate = out_device.is_some() && !shared;
    let saved_err = rustix::io::fcntl_dupfd_cloexec(err, 3)?;
    let saved_out = out_device
        .map(|_| rustix::io::fcntl_dupfd_cloexec(out, 3))
        .transpose()?;
    let (err_master, err_slave) = open_pty(err)?;
    let out_pty = separate.then(|| open_pty(out)).transpose()?;
    let (wake_read, wake_write) = rustix::pipe::pipe()?;

    rustix::io::fcntl_setfd(&wake_read, FdFlags::CLOEXEC)?;
    rustix::io::fcntl_setfd(&wake_write, FdFlags::CLOEXEC)?;
    let mut streams = vec![Stream {
        real: saved_err.as_raw_fd(),
        size: rustix::termios::tcgetwinsize(err).ok(),
        master: err_master,
        dead: false,
    }];
    let mut out_slave = None;

    if let (Some((master, slave)), Some(saved)) = (out_pty, &saved_out) {
        streams.push(Stream {
            real: saved.as_raw_fd(),
            size: rustix::termios::tcgetwinsize(out).ok(),
            master,
            dead: false,
        });
        out_slave = Some(slave);
    }

    for (i, stream) in streams.iter().enumerate() {
        MASTERS[i].store(stream.master.as_raw_fd(), Ordering::Relaxed);
        REALS[i].store(stream.real, Ordering::Relaxed);
    }

    SAVED_ERR.store(saved_err.as_raw_fd(), Ordering::Relaxed);
    SAVED_OUT.store(
        saved_out.as_ref().map_or(-1, AsRawFd::as_raw_fd),
        Ordering::Relaxed,
    );
    signals::end_cleanly();
    let relay = std::thread::Builder::new()
        .name("jaic-output".into())
        .spawn(move || relay(streams, wake_read, forward))
        .map_err(|_| Errno::AGAIN)?;

    *state = Some(Capture {
        saved_out,
        saved_err,
        wake: wake_write,
        relay,
    });
    let redirected = rustix::stdio::dup2_stderr(&err_slave).and_then(|()| {
        if shared {
            rustix::stdio::dup2_stdout(&err_slave)
        } else if let Some(slave) = &out_slave {
            rustix::stdio::dup2_stdout(slave)
        } else {
            Ok(())
        }
    });

    ACTIVE.store(true, Ordering::Relaxed);
    drop(state);

    if let Err(error) = redirected {
        release();
        return Err(error);
    }

    Ok(true)
}

/// Gives standard output and error back to the real terminal and hands over everything the
/// program wrote first, so nothing is lost or reordered. Does nothing when nothing is relayed.
pub(crate) fn release() {
    let Some(capture) = state().take() else {
        return;
    };

    // What Rust buffered for standard output goes out through the pseudo-terminal first.
    let _ = std::io::Write::flush(&mut std::io::stdout());

    if let Some(out) = &capture.saved_out {
        let _ = rustix::stdio::dup2_stdout(out);
    }

    let _ = rustix::stdio::dup2_stderr(&capture.saved_err);

    ACTIVE.store(false, Ordering::Relaxed);
    let _ = rustix::io::write(&capture.wake, b"x");
    let deadline = Instant::now() + FLUSH_LIMIT;

    while !capture.relay.is_finished() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(1));
    }

    if capture.relay.is_finished() {
        let _ = capture.relay.join();
    }

    for slot in MASTERS.iter().chain(&REALS) {
        slot.store(-1, Ordering::Relaxed);
    }
}

/// [`release`] for a process that is about to end where nothing may be locked or allocated (a
/// crash handler, an exit after a fatal error): reads what is left in the pseudo-terminals,
/// writes it out and puts the descriptors back, with system calls only.
pub(crate) fn release_now() {
    if !ACTIVE.swap(false, Ordering::Relaxed) {
        return;
    }

    let mut buffer = [0u8; 4096];

    for (master, real) in MASTERS.iter().zip(&REALS) {
        let (master, real) = (master.load(Ordering::Relaxed), real.load(Ordering::Relaxed));

        if master < 0 || real < 0 {
            continue;
        }

        // SAFETY: both are open while the relay runs, which `ACTIVE` said it did.
        #[allow(unsafe_code)]
        let (master, real) =
            unsafe { (BorrowedFd::borrow_raw(master), BorrowedFd::borrow_raw(real)) };

        while let Ok(n) = rustix::io::read(master, &mut buffer) {
            if n == 0 {
                break;
            }

            write_all(real, &buffer[..n]);

            if !readable(master) {
                break;
            }
        }
    }

    for (saved, restore) in [
        (
            &SAVED_OUT,
            rustix::stdio::dup2_stdout::<BorrowedFd<'_>> as fn(_) -> _,
        ),
        (&SAVED_ERR, rustix::stdio::dup2_stderr::<BorrowedFd<'_>>),
    ] {
        let fd = saved.load(Ordering::Relaxed);

        if fd >= 0 {
            // SAFETY: the saved descriptors stay open until `release` closes them.
            #[allow(unsafe_code)]
            let _ = restore(unsafe { BorrowedFd::borrow_raw(fd) });
        }
    }
}

/// Ending the process by `SIGINT` or `SIGTERM` while output is relayed.
///
/// The default action ends the process at once, and what the program wrote last is still in the
/// pseudo-terminals, never copied to the real terminal. The handler hands that over ([`release_now`])
/// and then takes the default action, so the process still ends by the signal and its parent sees
/// the usual status.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[allow(unsafe_code, reason = "`sigaction` has no safe wrapper in `rustix`")]
mod signals {
    use std::ffi::c_int;
    use std::sync::Once;

    const SIGINT: c_int = 2;
    const SIGTERM: c_int = 15;
    const SIG_DFL: usize = 0;

    #[cfg(target_os = "macos")]
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct SigAction {
        handler: usize,
        mask: u32,
        flags: c_int,
    }

    #[cfg(target_os = "linux")]
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct SigAction {
        handler: usize,
        mask: [u64; 16],
        flags: c_int,
        restorer: usize,
    }

    unsafe extern "C" {
        fn sigaction(sig: c_int, act: *const SigAction, old: *mut SigAction) -> c_int;
    }

    /// Puts the handler in place for each of the two signals whose action is still the default:
    /// one that is ignored (a job started in the background) or handled by someone else stays so.
    pub(super) fn end_cleanly() {
        static ONCE: Once = Once::new();

        ONCE.call_once(|| {
            for sig in [SIGINT, SIGTERM] {
                // SAFETY: an all-zero `sigaction` (default action, empty mask, no flags) is valid.
                let mut old: SigAction = unsafe { std::mem::zeroed() };

                // SAFETY: `old` is a properly laid out `sigaction` for the call to fill.
                if unsafe { sigaction(sig, std::ptr::null(), &raw mut old) } != 0
                    || old.handler != SIG_DFL
                {
                    continue;
                }

                // SAFETY: as above.
                let mut action: SigAction = unsafe { std::mem::zeroed() };
                let handler: extern "C" fn(c_int) = on_signal;

                action.handler = handler as usize;
                // SAFETY: `action` is a properly laid out `sigaction` naming `on_signal`.
                unsafe { sigaction(sig, &raw const action, std::ptr::null_mut()) };
            }
        });
    }

    /// Only system calls and atomics: it may run anywhere, even where the relay holds a lock.
    extern "C" fn on_signal(sig: c_int) {
        super::release_now();
        // SAFETY: an all-zero `sigaction` is the default action.
        let action: SigAction = unsafe { std::mem::zeroed() };

        // SAFETY: `action` is a properly laid out `sigaction`.
        unsafe { sigaction(sig, &raw const action, std::ptr::null_mut()) };

        // The signal is blocked while this handler runs: it takes effect, under the default
        // action, when the handler returns.
        if let Some(signal) = rustix::process::Signal::from_named_raw(sig) {
            let _ = rustix::process::kill_process(rustix::process::getpid(), signal);
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
mod signals {
    pub(super) fn end_cleanly() {
    }
}

/// Is there something to read on `fd` right now?
fn readable(fd: BorrowedFd<'_>) -> bool {
    let mut fds = [PollFd::new(&fd, PollFlags::IN)];

    poll(&mut fds, Some(&Timespec::default())).is_ok_and(|n| n > 0)
        && fds[0].revents().contains(PollFlags::IN)
}

/// Writes all of `bytes` to `fd`, waiting while the terminal is full. Bytes that cannot be
/// written (the terminal went away) are dropped.
fn write_all(fd: BorrowedFd<'_>, mut bytes: &[u8]) {
    while !bytes.is_empty() {
        match rustix::io::write(fd, bytes) {
            Ok(0) => return,
            Ok(n) => bytes = &bytes[n..],
            Err(Errno::INTR) => {}
            Err(Errno::AGAIN) => {
                let mut fds = [PollFd::new(&fd, PollFlags::OUT)];
                let _ = poll(&mut fds, None);
            }
            Err(_) => return,
        }
    }
}

/// Writes `text`, a status line or what follows it, to the real standard error.
pub(crate) fn write_status(text: &str) {
    let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);

    if active() {
        let fd = SAVED_ERR.load(Ordering::Relaxed);

        // SAFETY: open until `release`, which clears `ACTIVE` first.
        #[allow(unsafe_code)]
        write_all(unsafe { BorrowedFd::borrow_raw(fd) }, text.as_bytes());
    } else {
        use std::io::Write;
        let mut err = std::io::stderr().lock();
        let _ = err.write_all(text.as_bytes());
        let _ = err.flush();
    }
}

/// Writes relayed output to the real terminal `real`.
pub(crate) fn write_relayed(real: RawFd, bytes: &[u8]) {
    let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);

    // SAFETY: the relay's saved descriptors stay open while it runs.
    #[allow(unsafe_code)]
    write_all(unsafe { BorrowedFd::borrow_raw(real) }, bytes);
}

fn same_size(a: Option<&Winsize>, b: Option<&Winsize>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => {
            (a.ws_row, a.ws_col, a.ws_xpixel, a.ws_ypixel)
                == (b.ws_row, b.ws_col, b.ws_xpixel, b.ws_ypixel)
        }
        (None, None) => true,
        _ => false,
    }
}

/// Copies what the program writes to the real terminals until `wake` says to stop, then what is
/// left. The terminal's size is passed on to each pseudo-terminal when it changes: a window
/// resize reaches the program as the signal `SIGWINCH`, which the pseudo-terminal sends it.
fn relay(mut streams: Vec<Stream>, wake: OwnedFd, forward: Forward) {
    let mut buffer = vec![0u8; 16 * 1024];

    loop {
        let stopping = {
            let alive: Vec<usize> = (0..streams.len()).filter(|&i| !streams[i].dead).collect();
            let mut fds = vec![PollFd::new(&wake, PollFlags::IN)];

            fds.extend(
                alive
                    .iter()
                    .map(|&i| PollFd::new(&streams[i].master, PollFlags::IN)),
            );
            let _ = poll(&mut fds, Some(&WAKE));
            let ready: Vec<usize> = alive
                .iter()
                .enumerate()
                .filter(|(at, _)| !fds[at + 1].revents().is_empty())
                .map(|(_, &i)| i)
                .collect();

            let stopping = !fds[0].revents().is_empty();

            drop(fds);

            for i in ready {
                copy(&mut streams[i], &mut buffer, forward);
            }

            stopping
        };

        for stream in &mut streams {
            // SAFETY: the saved descriptor is open as long as the relay runs.
            #[allow(unsafe_code)]
            let real = unsafe { BorrowedFd::borrow_raw(stream.real) };
            let size = rustix::termios::tcgetwinsize(real).ok();

            if !same_size(size.as_ref(), stream.size.as_ref()) {
                if let Some(size) = size {
                    let _ = rustix::termios::tcsetwinsize(&stream.master, size);
                }

                stream.size = size;
            }
        }

        if stopping {
            for stream in &mut streams {
                while !stream.dead && readable(stream.master.as_fd()) {
                    copy(stream, &mut buffer, forward);
                }
            }

            return;
        }
    }
}

/// One read from a stream, handed on.
fn copy(stream: &mut Stream, buffer: &mut [u8], forward: Forward) {
    match rustix::io::read(&stream.master, &mut *buffer) {
        Ok(0) | Err(Errno::IO) => stream.dead = true,
        Ok(n) => forward(stream.real, &buffer[..n]),
        Err(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;
    use std::os::fd::AsFd;
    use std::process::{Command, Stdio};

    use super::*;

    /// What the child's relay is handed first: it never returns, so the relay stops reading and
    /// what the child writes next stays in the pseudo-terminal, where only a drain finds it.
    fn stall(_real: RawFd, _bytes: &[u8]) {
        loop {
            std::thread::park();
        }
    }

    /// The file the child with process id `child` creates once its last line is written.
    fn ready_file(child: u32) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("jaic-signal-ready-{child}"))
    }

    /// The child of [`output_still_in_the_pseudo_terminal_survives_a_signal`]: standard error is
    /// a terminal, so output is relayed. Run on its own, never as a test.
    #[test]
    #[ignore = "the child of output_still_in_the_pseudo_terminal_survives_a_signal"]
    fn signal_child() {
        use std::io::Write;

        assert!(install(stall).unwrap());
        println!("stalls the relay");
        std::io::stdout().flush().unwrap();
        std::thread::sleep(Duration::from_millis(500));
        println!("kept by the drain");
        std::io::stdout().flush().unwrap();
        // Tells the parent the line is written.
        let _ = std::fs::write(ready_file(std::process::id()), b"");

        std::thread::sleep(Duration::from_secs(60));
    }

    /// Output the relay has not read yet is written to the terminal when the compiler is ended by
    /// `SIGINT` or `SIGTERM`, and the process still ends by that signal.
    #[test]
    fn output_still_in_the_pseudo_terminal_survives_a_signal() {
        use rustix::process::{Pid, Signal};

        for (signal, number) in [(Signal::INT, 2), (Signal::TERM, 15)] {
            let master = rustix::pty::openpt(
                rustix::pty::OpenptFlags::RDWR | rustix::pty::OpenptFlags::NOCTTY,
            )
            .unwrap();

            rustix::pty::grantpt(&master).unwrap();
            rustix::pty::unlockpt(&master).unwrap();
            let name = rustix::pty::ptsname(&master, Vec::new()).unwrap();
            let slave = rustix::fs::open(
                name.as_c_str(),
                OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC,
                Mode::empty(),
            )
            .unwrap();
            let stdio = |fd: &OwnedFd| Stdio::from(fd.as_fd().try_clone_to_owned().unwrap());
            let mut child = Command::new(std::env::current_exe().unwrap())
                .args([
                    "--ignored",
                    "--exact",
                    "progress::capture::unix::tests::signal_child",
                    "--nocapture",
                ])
                .stdin(Stdio::null())
                .stdout(stdio(&slave))
                .stderr(stdio(&slave))
                .spawn()
                .unwrap();

            drop(slave);

            // Read the terminal while the child lives: closing the slave side discards output
            // nobody has read on some systems.
            let reader = std::thread::spawn({
                let mut file = std::fs::File::from(master);

                move || {
                    let mut text = Vec::new();
                    let mut chunk = [0u8; 1024];

                    while let Ok(n) = file.read(&mut chunk) {
                        if n == 0 {
                            break;
                        }

                        text.extend_from_slice(&chunk[..n]);
                    }

                    text
                }
            });
            let ready = ready_file(child.id());

            let started = Instant::now();

            while !ready.exists() {
                assert!(
                    started.elapsed() < Duration::from_secs(120),
                    "the child never got ready"
                );
                std::thread::sleep(Duration::from_millis(10));
            }

            rustix::process::kill_process(Pid::from_raw(child.id() as i32).unwrap(), signal)
                .unwrap();
            let status = child.wait().unwrap();

            let _ = std::fs::remove_file(&ready);

            // Once the child is gone the slave side is closed: reading ends there.
            let text = reader.join().unwrap();
            let text = String::from_utf8_lossy(&text);

            assert!(
                text.contains("kept by the drain"),
                "signal {number}: {text:?}"
            );
            assert_eq!(
                std::os::unix::process::ExitStatusExt::signal(&status),
                Some(number),
                "signal {number}: {status:?}"
            );
        }
    }
}
