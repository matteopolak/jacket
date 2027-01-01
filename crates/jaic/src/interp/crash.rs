//! What jaic says when native code it called for an interpreted program crashes.
//!
//! `#run` code and `jaic -interp` call foreign procedures directly, so a bad pointer passed to C
//! faults inside jaic's own process. Without a handler the process dies with a bare signal
//! and no hint of which call did it. While a foreign call is in progress (`ForeignCall`), a
//! fault handler — `sigaction` on an alternate stack for SIGSEGV, SIGBUS, SIGILL and SIGFPE,
//! a vectored exception handler on Windows — prints the foreign procedure, the Jai line that
//! called it and the interpreter's call stack, then exits with `CRASH_STATUS`.
//!
//! Several interpreted threads can be inside foreign calls at once (other threads run while
//! one is in C), so the call in progress is kept per OS thread: these faults are delivered
//! to the thread that caused them, which reports its own call and call stack.
//!
//! A fault in an interpreted load or store, outside a foreign call, is recovered when the thread
//! is inside `guard::guarded` (every top-level compile-time call is): the handler resumes at the
//! guard and the evaluation fails with an ordinary error.
//!
//! Faults outside a foreign call and a guard are not ours: the handler puts the previous action back and
//! returns, so the fault repeats under it (Rust's stack overflow report, or the default).
//! The report is built in a fixed buffer, without allocating, since the crash may have
//! happened inside `malloc`.
#![allow(unsafe_code)]

use std::cell::Cell;

use super::ExecState;
use super::addresses::AddressMap;
use crate::ir::Program;

/// Exit status after a crash in native code (see `crates/jaic-syntax/src/diagnostics.rs`).
pub const CRASH_STATUS: i32 = 121;

/// Frames of the interpreter's call stack shown at most, innermost first.
const MAX_SHOWN_FRAMES: usize = 24;

/// The foreign call in progress, read by the fault handler: the symbol's bytes, the calling
/// thread's interpreter state (its call stack and line), the program (null when no call is
/// in progress) and how the program's addresses map to host memory, so a fault is reported at
/// the address the program knows.
#[derive(Clone, Copy)]
struct Current {
    symbol: (*const u8, usize),
    state: *const ExecState,
    program: *const Program,
    addresses: AddressMap,
}

const NONE: Current = Current {
    symbol: (std::ptr::null(), 0),
    state: std::ptr::null(),
    program: std::ptr::null(),
    addresses: AddressMap::HOST,
};

thread_local! {
    // Constant-initialized and without a destructor: plain thread-local storage, which the
    // fault handler may read.
    static CURRENT: Cell<Current> = const { Cell::new(NONE) };
}

fn current() -> Current {
    CURRENT.with(Cell::get)
}

/// Publish `c` and return what was published before, in one thread-local access.
fn exchange(c: Current) -> Current {
    CURRENT.with(|cell| cell.replace(c))
}

fn publish(c: Current) {
    CURRENT.with(|cell| cell.set(c));
}

/// Marks a foreign call in progress on this thread for as long as it lives; nested calls (C
/// calling back into interpreted code that calls C again) restore the outer one when they end.
/// Entering is a few stores: it happens on every foreign call.
pub(super) struct ForeignCall {
    previous: Current,
}

impl ForeignCall {
    /// `state` is the calling thread's interpreter state, set aside for the call; `addresses`
    /// maps the program's addresses to host memory.
    pub(super) fn enter(
        symbol: &str,
        state: &ExecState,
        program: &Program,
        addresses: AddressMap,
    ) -> Self {
        install();
        ensure_alternate_stack();
        let previous = exchange(Current {
            symbol: (symbol.as_ptr(), symbol.len()),
            state,
            program,
            addresses,
        });

        Self {
            previous,
        }
    }
}

/// The foreign call in progress on one thread, carried to another thread that makes the call
/// for it (macOS forwards some calls to the main thread; see `native::main_thread`).
#[cfg(target_os = "macos")]
pub(super) struct Attribution(Current);

#[cfg(target_os = "macos")]
impl Attribution {
    pub(super) fn of_this_thread() -> Self {
        Self(current())
    }

    /// Attribute faults on this thread to the carried call until the result is dropped. The
    /// caller must keep its own `ForeignCall` alive until then (it waits for the result).
    pub(super) fn enter(self) -> ForeignCall {
        let previous = current();

        publish(self.0);
        ForeignCall {
            previous,
        }
    }
}

impl Drop for ForeignCall {
    fn drop(&mut self) {
        publish(self.previous);
    }
}

/// A fixed-size message buffer: the report must not allocate.
struct Report<const N: usize> {
    bytes: [u8; N],
    len: usize,
}

impl<const N: usize> Report<N> {
    const fn new() -> Self {
        Self {
            bytes: [0; N],
            len: 0,
        }
    }

    fn text(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.len]).unwrap_or("a fault")
    }
}

/// Bytes for the name of the fault (`describe`), which the handler keeps on its stack.
const WHAT_BYTES: usize = 160;

/// The report itself lives in a static buffer, not on the stack: the handler runs on the
/// thread's alternate signal stack, which Rust makes `SIGSTKSZ` bytes (8 KiB on x86-64
/// Linux), and overflowing it there kills the process before anything is printed.
struct ReportBuffer(std::cell::UnsafeCell<Report<8192>>);

// SAFETY: only the thread that sets `REPORTING` first touches the buffer.
unsafe impl Sync for ReportBuffer {
}

static REPORT: ReportBuffer = ReportBuffer(std::cell::UnsafeCell::new(Report::new()));

/// Set by the first thread to report a crash; another thread faulting meanwhile waits for
/// the process to exit instead of writing into the same buffer.
static REPORTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

impl<const N: usize> std::fmt::Write for Report<N> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        let room = self.bytes.len() - self.len;
        let n = s.len().min(room);

        self.bytes[self.len..self.len + n].copy_from_slice(&s.as_bytes()[..n]);
        self.len += n;
        Ok(())
    }
}

/// `path` relative to the directory jaic was started in when it is inside it, else
/// `<stdlib>/...` for a standard library file.
fn shown_path(path: &str) -> std::borrow::Cow<'_, str> {
    let inside = crate::display_base()
        .and_then(|b| b.to_str())
        .and_then(|base| path.strip_prefix(base))
        .filter(|rest| rest.starts_with(['/', '\\']) && rest.len() > 1);

    if let Some(rest) = inside {
        return rest[1..].into();
    }

    crate::display_stdlib_path(std::path::Path::new(path)).map_or(path.into(), Into::into)
}

/// The report for a fault while `current` was in progress: `what` names the fault.
fn write_report(current: Current, what: &str, out: &mut Report<8192>) {
    use std::fmt::Write;
    // SAFETY: `current` is only published while its `ForeignCall` (and so the symbol, the
    // thread's state and the program it points at) is alive, and the fault interrupted that
    // call on this thread.
    let (symbol, state, program) = unsafe {
        (
            std::slice::from_raw_parts(current.symbol.0, current.symbol.1),
            &*current.state,
            &*current.program,
        )
    };
    let symbol = std::str::from_utf8(symbol).unwrap_or("?");
    let at = |loc: Option<(u32, u32, u32)>| {
        loc.and_then(|(file, line, col)| {
            let path = program.file_paths.get(file as usize)?;
            Some((shown_path(path), line, col))
        })
    };

    if let Some((path, line, col)) = at(state.loc) {
        let _ = write!(out, "{path}:{line}:{col}: ");
    }

    let _ = writeln!(
        out,
        "error: native code crashed ({what}) while calling foreign procedure `{symbol}`"
    );
    // Frame k runs `calls[k].0`; it is at the line it called frame k + 1 from, and the
    // innermost frame is at the foreign call.
    let calls = &state.calls;
    let mut shown = 0;

    for k in (0..calls.len()).rev() {
        let name = program
            .func_names
            .get(calls[k].0.0 as usize)
            .map_or("", String::as_str);

        if name.is_empty() || name.starts_with("__") {
            continue;
        }

        if shown == 0 {
            let _ = writeln!(out, "note: call stack (innermost first):");
        }

        if shown == MAX_SHOWN_FRAMES {
            let _ = writeln!(out, "    ...");
            break;
        }

        let loc = calls.get(k + 1).map_or(state.loc, |c| c.1);
        // A polymorphic instance `name#N` is `name` to the user; `#run` stays as it is.
        let name = match name.split_once('#') {
            Some((base, _)) if !base.is_empty() => base,
            _ => name,
        };

        match at(loc) {
            Some((path, line, _)) => {
                let _ = writeln!(out, "    `{name}` at {path}:{line}");
            }
            None => {
                let _ = writeln!(out, "    `{name}`");
            }
        }

        shown += 1;
    }

    let _ = writeln!(
        out,
        "help: check the arguments passed to `{symbol}` (pointers and sizes) and its `#foreign` declaration against the C signature; jaic cannot continue after a crash in native code"
    );
}

/// The address to name for a fault at host address `host`: the program's own address when the
/// call in progress is a narrow program's and `host` is in its address space.
fn reported(host: usize) -> usize {
    current()
        .addresses
        .reported(crate::program_memory::HostAddr(host as u64)) as usize
}

/// Report the fault if a foreign call is in progress; false when it is not ours.
fn report_and_exit(what: &str) -> bool {
    let current = current();

    if current.program.is_null() || current.state.is_null() {
        return false;
    }

    if REPORTING.swap(true, std::sync::atomic::Ordering::Acquire) {
        // Another thread is reporting and exits the process when done: sleep until then
        // instead of spinning on the flag.
        sys::wait_forever();
    }

    // SAFETY: this thread set `REPORTING` first, so no other thread uses the buffer, and it
    // exits without returning.
    let out = unsafe { &mut *REPORT.0.get() };

    write_report(current, what, out);
    crate::progress::release_now();
    sys::write_stderr(&out.bytes[..out.len]);
    sys::exit_now(CRASH_STATUS)
}

/// Called before compiled code aborts the compiler process: a core file of the compiler is no use
/// for the program's own failure, and writing one for a large multithreaded process takes long
/// enough to look like a hang.
pub(super) fn skip_core_dump() {
    sys::skip_core_dump();
}

pub(super) fn install() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(sys::install);
}

thread_local! {
    static STACK_CHECKED: Cell<bool> = const { Cell::new(false) };
}

/// Gives the calling thread an alternate signal stack the report fits on, once. The one the
/// runtime sets up is as small as the CPU's signal frame allows, and the frame holds the CPU's
/// whole extended register state: on a machine whose state is large the report has no room, and
/// the fault ends the process with no message.
fn ensure_alternate_stack() {
    if !STACK_CHECKED.replace(true) {
        sys::ensure_alternate_stack();
    }
}

#[cfg(all(unix, any(target_os = "macos", target_os = "linux")))]
mod sys {
    use std::ffi::{c_int, c_void};

    const SIGILL: c_int = 4;
    const SIGFPE: c_int = 8;
    const SIGSEGV: c_int = 11;

    #[cfg(target_os = "macos")]
    pub(super) const SIGBUS: c_int = 10;

    #[cfg(target_os = "linux")]
    pub(super) const SIGBUS: c_int = 7;

    #[cfg(target_os = "macos")]
    const SA_SIGINFO: c_int = 0x40;

    #[cfg(target_os = "macos")]
    const SA_ONSTACK: c_int = 0x1;

    #[cfg(target_os = "linux")]
    const SA_SIGINFO: c_int = 4;

    #[cfg(target_os = "linux")]
    const SA_ONSTACK: c_int = 0x0800_0000;

    /// `SA_EXPOSE_TAGBITS`: `si_addr` keeps the top byte of the address, which arm64 leaves out
    /// of an access and Linux otherwise clears. x86-64 has no such byte.
    #[cfg(target_os = "linux")]
    const SA_WHOLE_ADDRESS: c_int = 0x800;

    /// macOS gives the whole address.
    #[cfg(target_os = "macos")]
    const SA_WHOLE_ADDRESS: c_int = 0;

    /// Offset of `si_addr` in `siginfo_t`.
    #[cfg(target_os = "macos")]
    const SI_ADDR: usize = 24;

    #[cfg(target_os = "linux")]
    const SI_ADDR: usize = 16;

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

    #[cfg(target_os = "macos")]
    #[repr(C)]
    struct AltStack {
        sp: *mut c_void,
        size: usize,
        flags: c_int,
    }

    #[cfg(target_os = "linux")]
    #[repr(C)]
    struct AltStack {
        sp: *mut c_void,
        flags: c_int,
        size: usize,
    }

    /// `SS_DISABLE`: no alternate stack is set.
    const SS_DISABLE: c_int = 4;
    const PROT_READ_WRITE: c_int = 3;
    const PROT_NONE: c_int = 0;

    #[cfg(target_os = "macos")]
    const MAP_PRIVATE_ANONYMOUS: c_int = 0x1002;

    #[cfg(target_os = "linux")]
    const MAP_PRIVATE_ANONYMOUS: c_int = 0x22;

    /// What the report needs on the alternate stack besides the signal frame.
    const REPORT_ROOM: usize = 64 * 1024;
    const PAGE: usize = 4096;

    unsafe extern "C" {
        fn sigaltstack(new: *const AltStack, old: *mut AltStack) -> c_int;

        fn mmap(
            at: *mut c_void,
            len: usize,
            prot: c_int,
            flags: c_int,
            fd: c_int,
            offset: i64,
        ) -> *mut c_void;

        fn mprotect(at: *mut c_void, len: usize, prot: c_int) -> c_int;
        fn sigaction(sig: c_int, act: *const SigAction, old: *mut SigAction) -> c_int;
        // `rustix` has no `_exit` outside its runtime support: async-signal-safe and final.
        fn _exit(status: c_int) -> !;
    }

    const SIGNALS: [c_int; 4] = [SIGSEGV, SIGBUS, SIGILL, SIGFPE];

    /// The actions in place before ours, by index in `SIGNALS`.
    static mut PREVIOUS: [Option<SigAction>; 4] = [None; 4];

    /// The calling thread's alternate stack is replaced by one of [`REPORT_ROOM`] bytes plus a
    /// guard page when it is missing or smaller. The new one is never freed: the thread may fault
    /// at any time before it ends.
    pub(super) fn ensure_alternate_stack() {
        // SAFETY: an all-zero `AltStack` is a valid out-parameter (`SS_ENABLE` is zero).
        let mut current: AltStack = unsafe { std::mem::zeroed() };

        // SAFETY: `current` is a properly laid out `stack_t`; a null new stack only queries.
        if unsafe { sigaltstack(std::ptr::null(), &raw mut current) } == 0
            && current.flags & SS_DISABLE == 0
            && current.size >= REPORT_ROOM
        {
            return;
        }

        let length = REPORT_ROOM + PAGE;
        // SAFETY: an anonymous mapping, kept for the life of the thread.
        let memory = unsafe {
            mmap(
                std::ptr::null_mut(),
                length,
                PROT_READ_WRITE,
                MAP_PRIVATE_ANONYMOUS,
                -1,
                0,
            )
        };

        if memory as isize == -1 {
            return;
        }

        // The lowest page nothing may touch, so running past the stack faults instead of
        // writing into the memory below it.
        // SAFETY: the first page of the mapping above.
        unsafe { mprotect(memory, PAGE, PROT_NONE) };
        let stack = AltStack {
            // SAFETY: inside the mapping.
            sp: unsafe { memory.add(PAGE) },
            flags: 0,
            size: REPORT_ROOM,
        };

        // SAFETY: `stack` describes memory that stays mapped.
        unsafe { sigaltstack(&raw const stack, std::ptr::null_mut()) };
    }

    pub(super) fn install() {
        let handler: extern "C" fn(c_int, *mut c_void, *mut c_void) = on_signal;

        for (i, &sig) in SIGNALS.iter().enumerate() {
            // SAFETY: an all-zero `sigaction` (no handler, empty mask, no flags) is valid.
            let mut action: SigAction = unsafe { std::mem::zeroed() };

            action.handler = handler as usize;
            // The fault may be a native stack overflow: run on the alternate stack Rust sets up
            // for its threads.
            action.flags = SA_SIGINFO | SA_ONSTACK | SA_WHOLE_ADDRESS;
            // SAFETY: as above.
            let mut old: SigAction = unsafe { std::mem::zeroed() };

            // SAFETY: `old` is a properly laid out `sigaction` for the call to fill.
            if unsafe { sigaction(sig, std::ptr::null(), &raw mut old) } == 0 {
                // SAFETY: `PREVIOUS` is written only here, and `install` runs once (`ONCE`),
                // before the handler that reads it is in place.
                unsafe { (*std::ptr::addr_of_mut!(PREVIOUS))[i] = Some(old) };
                // SAFETY: `action` is a properly laid out `sigaction` naming `on_signal`.
                unsafe { sigaction(sig, &raw const action, std::ptr::null_mut()) };
            }
        }
    }

    extern "C" fn on_signal(sig: c_int, info: *mut c_void, context: *mut c_void) {
        let address = if info.is_null() {
            0
        } else {
            // SAFETY: the kernel passes a `siginfo_t`; `si_addr` is at `SI_ADDR`.
            unsafe { std::ptr::read_unaligned(info.cast::<u8>().add(SI_ADDR).cast::<usize>()) }
        };

        let mut text = super::Report::<{ super::WHAT_BYTES }>::new();

        let what = describe(sig, super::reported(address), &mut text);

        if super::report_and_exit(what) {
            return;
        }

        // Interpreted code touched memory it does not own: resume in the guard that
        // `Interp::call` set up around it (see `guard.rs`).
        if (sig == SIGSEGV || sig == SIGBUS) && super::super::guard::redirect(address, context) {
            return;
        }

        // Not during a foreign call: put the previous action back and let the fault repeat
        // under it.
        if let Some(i) = SIGNALS.iter().position(|&s| s == sig) {
            // SAFETY: `PREVIOUS` was written before this handler was installed and is no longer
            // written.
            let previous = unsafe { (*std::ptr::addr_of!(PREVIOUS))[i] };
            // SAFETY: an all-zero `sigaction` is the default action.
            let action = previous.unwrap_or_else(|| unsafe { std::mem::zeroed() });

            // SAFETY: `action` is a properly laid out `sigaction`.
            unsafe { sigaction(sig, &raw const action, std::ptr::null_mut()) };
        }
    }

    pub(super) fn describe(
        sig: c_int,
        address: usize,
        out: &mut super::Report<{ super::WHAT_BYTES }>,
    ) -> &str {
        use std::fmt::Write;
        let _ = match sig {
            SIGSEGV => write!(
                out,
                "SIGSEGV, invalid memory access at address {address:#x}"
            ),
            SIGBUS => write!(out, "SIGBUS, bad memory access at address {address:#x}"),
            SIGILL => write!(out, "SIGILL, illegal instruction at {address:#x}"),
            SIGFPE => write!(
                out,
                "SIGFPE, arithmetic fault such as an integer division by zero"
            ),
            _ => write!(out, "signal {sig}"),
        };
        out.text()
    }

    pub(super) fn write_stderr(mut bytes: &[u8]) {
        while !bytes.is_empty() {
            // A raw `write` system call: async-signal-safe.
            match rustix::io::write(rustix::stdio::stderr(), bytes) {
                Ok(0) | Err(_) => return,
                Ok(n) => bytes = &bytes[n..],
            }
        }
    }

    pub(super) fn skip_core_dump() {
        // A core pattern that pipes to a handler (systemd-coredump, apport) ignores the size limit and
        // still stops every thread to stream the whole image, which on a process with many threads
        // outlasts the caller's patience. A process that is not dumpable is never dumped.
        #[cfg(target_os = "linux")]
        let _ =
            rustix::process::set_dumpable_behavior(rustix::process::DumpableBehavior::NotDumpable);
        let limit = rustix::process::getrlimit(rustix::process::Resource::Core);
        let _ = rustix::process::setrlimit(
            rustix::process::Resource::Core,
            rustix::process::Rlimit {
                current: Some(0),
                ..limit
            },
        );
    }

    pub(super) fn exit_now(status: i32) -> ! {
        // SAFETY: `_exit` is async-signal-safe and ends the process.
        unsafe { _exit(status) }
    }

    /// Block this thread until the process ends.
    pub(super) fn wait_forever() -> ! {
        loop {
            rustix::event::pause();
        }
    }
}

#[cfg(windows)]
mod sys {
    use windows_sys::Win32::Foundation::{
        EXCEPTION_ACCESS_VIOLATION, EXCEPTION_ILLEGAL_INSTRUCTION, EXCEPTION_IN_PAGE_ERROR,
        EXCEPTION_INT_DIVIDE_BY_ZERO, EXCEPTION_PRIV_INSTRUCTION, EXCEPTION_STACK_OVERFLOW,
    };
    use windows_sys::Win32::Storage::FileSystem::WriteFile;
    use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE};
    use windows_sys::Win32::System::Diagnostics::Debug::{
        AddVectoredExceptionHandler, EXCEPTION_CONTINUE_EXECUTION, EXCEPTION_CONTINUE_SEARCH,
        EXCEPTION_POINTERS,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, INFINITE, Sleep, TerminateProcess,
    };

    pub(super) fn ensure_alternate_stack() {
    }

    pub(super) fn install() {
        // SAFETY: registers a handler with the documented signature.
        unsafe { AddVectoredExceptionHandler(1, Some(on_exception)) };
    }

    unsafe extern "system" fn on_exception(pointers: *mut EXCEPTION_POINTERS) -> i32 {
        // SAFETY: Windows passes valid exception pointers.
        let record = unsafe { &*(*pointers).ExceptionRecord };

        let address = record.ExceptionAddress as usize;

        let target = if record.NumberParameters >= 2 {
            record.ExceptionInformation[1]
        } else {
            0
        };

        let mut text = super::Report::<{ super::WHAT_BYTES }>::new();

        let what = {
            use std::fmt::Write;
            let _ = match record.ExceptionCode {
                EXCEPTION_ACCESS_VIOLATION | EXCEPTION_IN_PAGE_ERROR => {
                    write!(
                        text,
                        "access violation at address {:#x}",
                        super::reported(target)
                    )
                }
                EXCEPTION_ILLEGAL_INSTRUCTION | EXCEPTION_PRIV_INSTRUCTION => {
                    write!(text, "illegal instruction at {address:#x}")
                }
                EXCEPTION_INT_DIVIDE_BY_ZERO => write!(text, "integer division by zero"),
                EXCEPTION_STACK_OVERFLOW => write!(text, "stack overflow"),
                _ => return EXCEPTION_CONTINUE_SEARCH,
            };
            text.text()
        };

        super::report_and_exit(what);

        // As the signal handler does (see `guard.rs`).
        if matches!(
            record.ExceptionCode,
            EXCEPTION_ACCESS_VIOLATION | EXCEPTION_IN_PAGE_ERROR
        ) && super::super::guard::redirect(target, pointers.cast())
        {
            return EXCEPTION_CONTINUE_EXECUTION;
        }

        EXCEPTION_CONTINUE_SEARCH
    }

    pub(super) fn write_stderr(bytes: &[u8]) {
        let mut written = 0u32;
        // SAFETY: GetStdHandle has no preconditions.
        let stderr = unsafe { GetStdHandle(STD_ERROR_HANDLE) };

        // SAFETY: writes the initialized bytes of a live slice; a missing handle fails the call.
        unsafe {
            WriteFile(
                stderr,
                bytes.as_ptr(),
                bytes.len() as u32,
                &raw mut written,
                std::ptr::null_mut(),
            )
        };
    }

    pub(super) fn skip_core_dump() {
    }

    pub(super) fn exit_now(status: i32) -> ! {
        // SAFETY: GetCurrentProcess has no preconditions; terminating this process ends it.
        unsafe { TerminateProcess(GetCurrentProcess(), status as u32) };
        std::process::abort()
    }

    /// Block this thread until the process ends.
    pub(super) fn wait_forever() -> ! {
        loop {
            // SAFETY: suspends the calling thread.
            unsafe { Sleep(INFINITE) }
        }
    }
}

#[cfg(not(any(windows, all(unix, any(target_os = "macos", target_os = "linux")))))]
mod sys {
    pub fn install() {
    }

    pub fn ensure_alternate_stack() {
    }

    pub fn write_stderr(_bytes: &[u8]) {
    }

    pub fn skip_core_dump() {
    }

    pub fn exit_now(status: i32) -> ! {
        std::process::exit(status)
    }

    pub fn wait_forever() -> ! {
        loop {
            std::thread::park();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::FuncId;

    fn program() -> Program {
        Program {
            file_paths: vec!["/work/main.jai".into(), "/elsewhere/lib.jai".into()],
            func_names: vec![
                "main".into(),
                "helper#3".into(),
                "__hidden".into(),
                String::new(),
                "#run".into(),
                "inner".into(),
            ],
            ..Default::default()
        }
    }

    fn report_for(state: &ExecState, program: &Program, symbol: &str) -> String {
        let current = Current {
            symbol: (symbol.as_ptr(), symbol.len()),
            state,
            program,
            addresses: AddressMap::HOST,
        };
        let mut out = Report::<8192>::new();

        write_report(current, "SIGSEGV, test", &mut out);
        out.text().to_string()
    }

    #[test]
    fn the_report_names_the_call_the_line_and_the_visible_frames() {
        let program = program();
        let state = ExecState {
            // Each frame is shown at the line it called the next one from; the innermost, `inner`,
            // at the foreign call. The hidden and unnamed procedures are left out.
            calls: vec![
                (FuncId(0), Some((0, 3, 1))),
                (FuncId(1), Some((0, 4, 2))),
                (FuncId(2), Some((0, 5, 1))),
                (FuncId(3), None),
                (FuncId(4), Some((1, 9, 1))),
                (FuncId(5), Some((1, 12, 3))),
            ],
            loc: Some((1, 12, 7)),
            ..Default::default()
        };
        let text = report_for(&state, &program, "strlen");
        let lines: Vec<&str> = text.lines().collect();

        assert!(
            lines[0].ends_with(
                ":12:7: error: native code crashed (SIGSEGV, test) while calling foreign procedure `strlen`"
            ),
            "{text}"
        );
        assert_eq!(lines[1], "note: call stack (innermost first):");
        assert_eq!(lines[2], "    `inner` at /elsewhere/lib.jai:12");
        assert_eq!(lines[3], "    `#run` at /elsewhere/lib.jai:12");
        assert_eq!(lines[4], "    `helper` at /work/main.jai:5");
        assert_eq!(lines[5], "    `main` at /work/main.jai:4");
        assert!(lines[6].starts_with("help: check the arguments passed to `strlen`"));
        assert_eq!(lines.len(), 7, "{text}");
    }

    #[test]
    fn a_frame_without_a_known_file_is_shown_by_name_only() {
        let mut program = program();

        program.file_paths.clear();
        let state = ExecState {
            calls: vec![(FuncId(0), Some((0, 1, 1)))],
            loc: Some((0, 1, 1)),
            ..Default::default()
        };
        let text = report_for(&state, &program, "puts");

        assert!(text.starts_with("error: native code crashed"), "{text}");
        assert!(text.contains("\n    `main`\n"), "{text}");
    }

    /// The Linux kernel hands a core dump to a piped handler whatever the size limit says, so the
    /// process must also stop being dumpable.
    #[cfg(target_os = "linux")]
    #[test]
    fn skipping_the_core_dump_makes_the_process_undumpable() {
        use rustix::process::{DumpableBehavior, dumpable_behavior, set_dumpable_behavior};

        let before = dumpable_behavior().unwrap();

        skip_core_dump();
        let after = dumpable_behavior().unwrap();

        set_dumpable_behavior(before).unwrap();
        assert_eq!(after, DumpableBehavior::NotDumpable);
    }

    #[test]
    fn deep_call_stacks_are_cut_after_the_shown_limit() {
        let mut program = program();

        program.func_names = vec!["recur".into()];
        let state = ExecState {
            calls: vec![(FuncId(0), Some((0, 2, 1))); MAX_SHOWN_FRAMES + 5],
            loc: Some((0, 2, 1)),
            ..Default::default()
        };
        let text = report_for(&state, &program, "memcpy");

        assert_eq!(text.matches("    `recur` at").count(), MAX_SHOWN_FRAMES);
        assert!(text.contains("\n    ...\n"), "{text}");
    }

    #[test]
    fn a_stack_of_hidden_procedures_prints_no_call_stack_note() {
        let program = program();
        let state = ExecState {
            calls: vec![(FuncId(2), None), (FuncId(3), None)],
            ..Default::default()
        };
        let text = report_for(&state, &program, "abort");

        assert!(!text.contains("call stack"), "{text}");
    }

    #[test]
    fn reports_stop_at_the_buffer_end_instead_of_failing() {
        use std::fmt::Write;
        let mut small = Report::<4>::new();

        write!(small, "abcdef").unwrap();
        assert_eq!(small.text(), "abcd");
        write!(small, "more").unwrap();
        assert_eq!(small.text(), "abcd");
        let mut broken = Report::<2>::new();

        broken.bytes = [0xff, 0xfe];
        broken.len = 2;
        assert_eq!(broken.text(), "a fault");
    }

    #[test]
    fn paths_are_shown_relative_only_inside_the_display_base() {
        // Nothing sets the base in this process unless another test did: either way an
        // unrelated path is left alone.
        assert_eq!(shown_path("/nowhere/at/all.jai"), "/nowhere/at/all.jai");

        if let Some(base) = crate::display_base().and_then(|b| b.to_str()) {
            let inside = format!("{base}/inside.jai");

            assert_eq!(shown_path(&inside), "inside.jai");
            assert_eq!(shown_path(base), base);
        }
    }

    #[test]
    fn foreign_calls_nest_and_restore_the_outer_call() {
        let program = program();
        let state = ExecState::default();

        assert!(current().program.is_null());
        {
            let _outer = ForeignCall::enter("outer", &state, &program, AddressMap::HOST);

            assert_eq!(current().symbol.1, "outer".len());
            {
                let _inner = ForeignCall::enter("nested", &state, &program, AddressMap::HOST);

                assert_eq!(current().symbol.1, "nested".len());
            }
            assert_eq!(current().symbol.1, "outer".len());
        }
        assert!(current().program.is_null());
        // Outside a call a fault is not ours.
        assert!(!report_and_exit("SIGSEGV"));
    }

    /// A narrow program's addresses are offsets into its window: a fault in its memory is named
    /// at the address the program used, one outside it at the host's. Only a 64-bit host gives a
    /// narrow program a window.
    #[cfg(target_pointer_width = "64")]
    #[test]
    fn a_fault_in_a_narrow_programs_call_names_the_programs_address() {
        let program = program();
        let state = ExecState::default();
        let window = AddressMap::window(0x7000_0000_0000, 4, 64 << 10, 0xC000_0000);
        let _call = ForeignCall::enter("memcpy", &state, &program, window);

        assert_eq!(reported(0x7000_8000_0010), 0x8000_0010);
        assert_eq!(reported(0x10), 0x10);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_call_carried_to_another_thread_is_attributed_there() {
        let program = program();
        let state = ExecState::default();
        let _call = ForeignCall::enter("carried", &state, &program, AddressMap::HOST);
        let carried = Attribution::of_this_thread();
        let program_address = &raw const program as usize;

        struct Moved(Attribution);

        // SAFETY: the carried call only names data that outlives the scope below.
        unsafe impl Send for Moved {
        }

        let moved = Moved(carried);

        std::thread::scope(|scope| {
            scope.spawn(move || {
                let moved = moved;

                assert!(current().program.is_null());
                let call = moved.0.enter();

                assert_eq!(current().symbol.1, "carried".len());
                assert_eq!(current().program as usize, program_address);
                drop(call);
                assert!(current().program.is_null());
            });
        });
    }

    #[cfg(all(unix, any(target_os = "macos", target_os = "linux")))]
    #[test]
    fn faults_are_named_by_signal() {
        let name = |sig: i32, address: usize| {
            let mut text = Report::<WHAT_BYTES>::new();
            sys::describe(sig, address, &mut text).to_string()
        };

        assert_eq!(
            name(11, 0x10),
            "SIGSEGV, invalid memory access at address 0x10"
        );
        assert_eq!(name(4, 0x20), "SIGILL, illegal instruction at 0x20");
        assert_eq!(
            name(8, 0),
            "SIGFPE, arithmetic fault such as an integer division by zero"
        );
        assert!(name(sys::SIGBUS, 0x30).starts_with("SIGBUS, bad memory access at address 0x30"));
        assert_eq!(name(99, 0), "signal 99");
    }

    /// The report is written on the alternate signal stack, which the runtime sizes for the signal
    /// frame (as large as the CPU's extended state needs) and little more: with too little room the
    /// handler overflows it and the process dies with no message. A foreign call gives its thread
    /// a stack the report fits on, so a fault taken on a thread whose stack has next to no room
    /// beyond the frame is still named.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_fault_is_reported_from_a_small_alternate_stack() {
        use std::io::Read;

        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "interp::crash::tests::fault_on_a_small_alternate_stack",
                "--nocapture",
            ])
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut pipe = child.stderr.take().unwrap();
        let reader = std::thread::spawn(move || {
            let mut text = String::new();

            let _ = pipe.read_to_string(&mut text);

            text
        });
        let started = std::time::Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break Some(status);
            }

            if started.elapsed() > std::time::Duration::from_secs(60) {
                child.kill().unwrap();
                child.wait().unwrap();

                break None;
            }

            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        let stderr = reader.join().unwrap();

        assert_eq!(
            status.and_then(|s| s.code()),
            Some(CRASH_STATUS),
            "{stderr}"
        );
        assert!(stderr.contains("native code crashed"), "{stderr}");
    }

    /// The fault of [`a_fault_is_reported_from_a_small_alternate_stack`], taken in a process of
    /// its own: it ends that process.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "run by a_fault_is_reported_from_a_small_alternate_stack"]
    #[allow(unsafe_code)]
    fn fault_on_a_small_alternate_stack() {
        use std::ffi::{c_int, c_ulong, c_void};

        // What the handler may use beyond the signal frame.
        const ROOM: usize = 512;
        const AT_MINSIGSTKSZ: c_ulong = 51;

        #[repr(C)]
        struct Stack {
            sp: *mut c_void,
            flags: c_int,
            size: usize,
        }

        unsafe extern "C" {
            fn sigaltstack(new: *const Stack, old: *mut Stack) -> c_int;
            fn getauxval(kind: c_ulong) -> c_ulong;

            fn mmap(
                at: *mut c_void,
                len: usize,
                prot: c_int,
                flags: c_int,
                fd: c_int,
                offset: i64,
            ) -> *mut c_void;

            fn mprotect(at: *mut c_void, len: usize, prot: c_int) -> c_int;
        }

        std::thread::spawn(|| {
            // SAFETY: `getauxval` only reads the auxiliary vector.
            let frame = usize::try_from(unsafe { getauxval(AT_MINSIGSTKSZ) }).unwrap_or(0);
            let size = frame.max(2048) + ROOM;
            // A page nothing may touch below the stack: running past it is a fault, not a quiet
            // write into the neighbouring memory.
            let page = 4096;
            let (read_write, none, private_anonymous) = (3, 0, 0x22);
            let length = size.next_multiple_of(page) + page;
            // SAFETY: an anonymous mapping that is never unmapped.
            let memory = unsafe {
                mmap(
                    std::ptr::null_mut(),
                    length,
                    read_write,
                    private_anonymous,
                    -1,
                    0,
                )
            };

            assert_ne!(memory as isize, -1);
            // SAFETY: the first page of the mapping.
            assert_eq!(unsafe { mprotect(memory, page, none) }, 0);
            let stack = Stack {
                // SAFETY: inside the mapping.
                sp: unsafe { memory.add(page) },
                flags: 0,
                size: length - page,
            };

            // SAFETY: `stack` describes memory that is never freed.
            let set = unsafe { sigaltstack(&raw const stack, std::ptr::null_mut()) };

            assert_eq!(set, 0);
            let program = program();
            let state = ExecState::default();
            let _call = ForeignCall::enter("probe", &state, &program, AddressMap::HOST);

            // SAFETY: none; this is the fault the handler reports.
            unsafe { std::ptr::write_volatile(0x10 as *mut u8, 1) };
        })
        .join()
        .unwrap();
    }
}
