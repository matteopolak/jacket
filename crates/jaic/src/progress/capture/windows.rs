//! Terminal output of the program, on Windows: while a live status is up, the standard output and
//! error handles of the process, and the file descriptors 1 and 2 of the C runtimes loaded in it,
//! point at a pipe, and a relay thread copies what is written there to the real console. Children
//! that inherit the handles write to the pipe too. A pipe is not a console, so a child that asks
//! whether it has one finds none and prints no colours, and it cannot read the window size.
#![allow(unsafe_code)]
use std::ffi::c_void;
use std::os::windows::io::AsRawHandle;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    CloseHandle, DUPLICATE_SAME_ACCESS, DuplicateHandle, ERROR_OPERATION_ABORTED, GetLastError,
    HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{ReadFile, WriteFile};
use windows_sys::Win32::System::Console::{
    ENABLE_PROCESSED_OUTPUT, ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleMode, GetStdHandle,
    STD_ERROR_HANDLE, STD_OUTPUT_HANDLE, SetConsoleMode, SetStdHandle, WriteConsoleW,
};
use windows_sys::Win32::System::IO::CancelSynchronousIo;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress, LoadLibraryA};
use windows_sys::Win32::System::Pipes::{CreatePipe, PeekNamedPipe};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

use super::Forward;
use crate::toolchain::Toolchain;

/// Output is being relayed.
static ACTIVE: AtomicBool = AtomicBool::new(false);

/// The relay should end once the pipe is empty.
static STOP: AtomicBool = AtomicBool::new(false);

/// What [`release_now`] needs: the real console, the read end of the pipe and the saved standard
/// output and error handles. `0` is none.
static REAL: AtomicIsize = AtomicIsize::new(0);
static PIPE: AtomicIsize = AtomicIsize::new(0);
static SAVED_OUT: AtomicIsize = AtomicIsize::new(0);
static SAVED_ERR: AtomicIsize = AtomicIsize::new(0);

/// One write to the real console at a time, so a status line and relayed output never mix
/// inside a line. It holds the bytes of a character that a write ended inside of.
static WRITING: Mutex<Vec<u8>> = Mutex::new(Vec::new());

/// How long a release waits for the relay to hand over what it has read.
const FLUSH_LIMIT: Duration = Duration::from_secs(2);

struct Capture {
    saved_out: HANDLE,
    saved_err: HANDLE,
    /// Whether standard output went to the pipe as well.
    out_redirected: bool,
    write: HANDLE,
    relay: JoinHandle<()>,
}

// SAFETY: the handles are process-wide and used from whichever thread installs or releases.
unsafe impl Send for Capture {
}

static STATE: Mutex<Option<Capture>> = Mutex::new(None);

fn state() -> MutexGuard<'static, Option<Capture>> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether the program's standard output and error are being relayed.
pub(crate) fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

fn console_mode(handle: HANDLE) -> Option<u32> {
    let mut mode = 0;

    // SAFETY: `mode` is a valid out pointer; a handle that is no console just fails.
    (!handle.is_null() && unsafe { GetConsoleMode(handle, &raw mut mode) } != 0).then_some(mode)
}

/// An exported function of a C runtime that is loaded, by name.
fn export<T: Copy>(module: *mut c_void, name: &[u8]) -> Option<T> {
    debug_assert!(name.ends_with(&[0]));
    debug_assert_eq!(size_of::<T>(), size_of::<usize>());

    if module.is_null() {
        return None;
    }

    // SAFETY: `module` is a loaded module and `name` is NUL-terminated.
    let found = unsafe { GetProcAddress(module, name.as_ptr()) }?;

    // SAFETY: `T` is the function pointer type the caller names for this export.
    Some(unsafe { std::mem::transmute_copy::<_, T>(&found) })
}

type Flush = unsafe extern "C" fn(*mut c_void) -> i32;
type Dup2 = unsafe extern "C" fn(i32, i32) -> i32;
type OpenOsHandle = unsafe extern "C" fn(isize, i32) -> i32;
type Close = unsafe extern "C" fn(i32) -> i32;
type IobFunc = unsafe extern "C" fn(u32) -> *mut c_void;
type ArrayFunc = unsafe extern "C" fn() -> *mut c_void;
type SetBuffer = unsafe extern "C" fn(*mut c_void, *mut u8, i32, usize) -> i32;

/// The C runtimes that are loaded, as the toolchain names them. The one that prints is loaded here
/// when it is not yet, so the descriptors it caches are redirected with the rest; a library that
/// brings it later finds the pipe in the standard handles instead.
fn runtimes() -> Vec<*mut c_void> {
    let dlls = Toolchain::interpreter()
        .runtime
        .dlls
        .expect("a Windows toolchain names its runtime DLLs");
    let names = [dlls.stdio, dlls.c].map(|name| format!("{name}\0"));

    // SAFETY: the name is NUL-terminated; a system library.
    unsafe {
        LoadLibraryA(names[0].as_ptr());
    }

    names
        .iter()
        // SAFETY: the name is NUL-terminated.
        .map(|name| unsafe { GetModuleHandleA(name.as_ptr()) })
        .filter(|module| !module.is_null())
        .collect()
}

/// A second handle to what `handle` is, which stays open when the original is closed.
fn duplicate(handle: HANDLE) -> HANDLE {
    let mut copy: HANDLE = std::ptr::null_mut();

    // SAFETY: duplicating a handle of this process into this process.
    let duplicated = unsafe {
        DuplicateHandle(
            GetCurrentProcess(),
            handle,
            GetCurrentProcess(),
            &raw mut copy,
            0,
            0,
            DUPLICATE_SAME_ACCESS,
        )
    };

    if duplicated == 0 {
        std::ptr::null_mut()
    } else {
        copy
    }
}

/// Makes descriptor `fd` of the C runtime `module` write to `handle`.
fn point_descriptor(module: *mut c_void, fd: i32, handle: HANDLE) {
    let (Some(dup2), Some(open), Some(close)) = (
        export::<Dup2>(module, b"_dup2\0"),
        export::<OpenOsHandle>(module, b"_open_osfhandle\0"),
        export::<Close>(module, b"_close\0"),
    ) else {
        return;
    };
    let copy = duplicate(handle);

    if copy.is_null() {
        return;
    }

    // `_O_TEXT`: the runtime's descriptors 1 and 2 are text mode, and so stay.
    // SAFETY: the runtime owns `copy` from here and closes it with the descriptor.
    unsafe {
        let temporary = open(copy as isize, 0x4000);

        if temporary < 0 {
            CloseHandle(copy);
            return;
        }

        dup2(temporary, fd);
        close(temporary);
    }
}

/// The `FILE` of standard stream `fd` (1 or 2) in a C runtime, or null.
fn stream(module: *mut c_void, fd: u32) -> *mut c_void {
    if let Some(iob) = export::<IobFunc>(module, b"__acrt_iob_func\0") {
        // SAFETY: the universal runtime's table of the standard streams.
        return unsafe { iob(fd) };
    }

    // The older runtime has the streams in an array of 48-byte records.
    export::<ArrayFunc>(module, b"__iob_func\0").map_or(std::ptr::null_mut(), |table| {
        // SAFETY: the array has the three standard streams.
        unsafe { table().cast::<u8>().add(fd as usize * 48).cast() }
    })
}

/// Makes the runtime write standard output and error without a buffer: the pipe is no terminal,
/// so the runtime would otherwise keep what a program prints until it exits.
fn unbuffer(module: *mut c_void) {
    let Some(setvbuf) = export::<SetBuffer>(module, b"setvbuf\0") else {
        return;
    };

    for fd in [1, 2] {
        let stream = stream(module, fd);

        if !stream.is_null() {
            // SAFETY: a standard stream; no buffer and `_IONBF`.
            unsafe {
                setvbuf(stream, std::ptr::null_mut(), 4, 0);
            }
        }
    }
}

fn flush_runtimes(modules: &[*mut c_void]) {
    for &module in modules {
        if let Some(fflush) = export::<Flush>(module, b"fflush\0") {
            // SAFETY: `fflush(NULL)` flushes every open stream.
            unsafe {
                fflush(std::ptr::null_mut());
            }
        }
    }
}

/// Points standard output (when it is a console too) and error at a pipe and starts the relay
/// that hands what arrives there to `forward`, and turns on escape codes for the console.
/// `Ok(false)`: standard error is not a console, so there is nothing to do.
pub(crate) fn install(forward: Forward) -> std::io::Result<bool> {
    let mut state = state();

    if state.is_some() {
        return Ok(true);
    }

    // SAFETY: plain queries of the process's standard handles.
    let (out, err) = unsafe {
        (
            GetStdHandle(STD_OUTPUT_HANDLE),
            GetStdHandle(STD_ERROR_HANDLE),
        )
    };

    let Some(mode) = console_mode(err) else {
        return Ok(false);
    };
    let out_redirected = console_mode(out).is_some();
    // A runtime that is pointed elsewhere closes the handle it held, which is the process's own
    // standard handle: these copies are what stays.
    let (out, err) = (
        if out_redirected {
            duplicate(out)
        } else {
            out
        },
        duplicate(err),
    );

    if err.is_null() {
        return Err(std::io::Error::last_os_error());
    }

    // The status redraws its line with escape codes, which an older console prints as text.
    if mode & ENABLE_VIRTUAL_TERMINAL_PROCESSING == 0
        // SAFETY: `err` is a console.
        && unsafe {
            SetConsoleMode(
                err,
                mode | ENABLE_PROCESSED_OUTPUT | ENABLE_VIRTUAL_TERMINAL_PROCESSING,
            )
        } == 0
    {
        return Err(std::io::Error::last_os_error());
    }

    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: std::ptr::null_mut(),
        // The write end is inherited by the children that print.
        bInheritHandle: 1,
    };
    let (mut read, mut write): (HANDLE, HANDLE) = (std::ptr::null_mut(), std::ptr::null_mut());

    // SAFETY: valid out pointers and attributes.
    if unsafe {
        CreatePipe(
            &raw mut read,
            &raw mut write,
            &raw const attributes,
            64 * 1024,
        )
    } == 0
    {
        return Err(std::io::Error::last_os_error());
    }

    // The read end stays with this process.
    // SAFETY: `read` was just made.
    unsafe {
        SetHandleInformation(read, HANDLE_FLAG_INHERIT, 0);
    }
    let modules = runtimes();

    for &module in &modules {
        point_descriptor(module, 2, write);

        if out_redirected {
            point_descriptor(module, 1, write);
        }

        unbuffer(module);
    }

    REAL.store(err as isize, Ordering::Relaxed);
    PIPE.store(read as isize, Ordering::Relaxed);
    SAVED_ERR.store(err as isize, Ordering::Relaxed);
    SAVED_OUT.store(out as isize, Ordering::Relaxed);
    STOP.store(false, Ordering::Relaxed);
    let read_end = read as isize;
    let relay = std::thread::Builder::new()
        .name("jaic-output".into())
        .spawn(move || relay(read_end as HANDLE, forward))?;

    *state = Some(Capture {
        saved_out: out,
        saved_err: err,
        out_redirected,
        write,
        relay,
    });

    // SAFETY: `write` is open and inheritable.
    unsafe {
        SetStdHandle(STD_ERROR_HANDLE, write);

        if out_redirected {
            SetStdHandle(STD_OUTPUT_HANDLE, write);
        }
    }

    ACTIVE.store(true, Ordering::Relaxed);

    Ok(true)
}

/// Gives standard output and error back to the real console and hands over everything the
/// program wrote first, so nothing is lost or reordered. Does nothing when nothing is relayed.
pub(crate) fn release() {
    let Some(capture) = state().take() else {
        return;
    };

    // What Rust buffered for standard output goes out through the pipe first.
    let _ = std::io::Write::flush(&mut std::io::stdout());
    let modules = runtimes();

    flush_runtimes(&modules);

    for &module in &modules {
        point_descriptor(module, 2, capture.saved_err);

        if capture.out_redirected {
            point_descriptor(module, 1, capture.saved_out);
        }
    }

    // SAFETY: the saved handles are the process's own and still open.
    unsafe {
        SetStdHandle(STD_ERROR_HANDLE, capture.saved_err);

        if capture.out_redirected {
            SetStdHandle(STD_OUTPUT_HANDLE, capture.saved_out);
        }
    }

    ACTIVE.store(false, Ordering::Relaxed);
    STOP.store(true, Ordering::Relaxed);
    // The pipe ends when the last writer closes it; a child that still holds it is cut off.
    // SAFETY: this process's copy, no longer a standard handle.
    unsafe {
        CloseHandle(capture.write);
    }
    let deadline = Instant::now() + FLUSH_LIMIT;
    let thread = capture.relay.as_raw_handle() as HANDLE;

    while !capture.relay.is_finished() && Instant::now() < deadline {
        // SAFETY: the thread handle is open while `relay` is not joined.
        unsafe {
            CancelSynchronousIo(thread);
        }
        std::thread::sleep(Duration::from_millis(1));
    }

    if capture.relay.is_finished() {
        let _ = capture.relay.join();

        // SAFETY: the relay no longer reads it.
        unsafe {
            CloseHandle(PIPE.load(Ordering::Relaxed) as HANDLE);
        }
    }

    REAL.store(0, Ordering::Relaxed);
    PIPE.store(0, Ordering::Relaxed);
}

/// [`release`] for a process that is about to end where nothing may be locked or allocated (a
/// crash handler, an exit after a fatal error): writes out what is left in the pipe and puts the
/// standard handles back, with system calls only.
pub(crate) fn release_now() {
    if !ACTIVE.swap(false, Ordering::Relaxed) {
        return;
    }

    let (real, pipe) = (
        REAL.load(Ordering::Relaxed) as HANDLE,
        PIPE.load(Ordering::Relaxed) as HANDLE,
    );
    let mut buffer = [0u8; 4096];

    loop {
        let waiting = available(pipe);

        if waiting == 0 {
            break;
        }

        let mut read = 0;

        // SAFETY: the buffer is valid for its length, and `waiting` bytes are there to read.
        let ok = unsafe {
            ReadFile(
                pipe,
                buffer.as_mut_ptr(),
                waiting.min(buffer.len() as u32),
                &raw mut read,
                std::ptr::null_mut(),
            )
        };

        if ok == 0 || read == 0 {
            break;
        }

        write_raw(real, &buffer[..read as usize]);
    }

    // SAFETY: the saved handles stay open until `release` closes them.
    unsafe {
        SetStdHandle(
            STD_ERROR_HANDLE,
            SAVED_ERR.load(Ordering::Relaxed) as HANDLE,
        );
        let out = SAVED_OUT.load(Ordering::Relaxed) as HANDLE;

        if !out.is_null() {
            SetStdHandle(STD_OUTPUT_HANDLE, out);
        }
    }
}

/// How many bytes can be read from `pipe` without waiting.
fn available(pipe: HANDLE) -> u32 {
    let mut waiting = 0;

    // SAFETY: valid out pointer; a pipe handle.
    let ok = unsafe {
        PeekNamedPipe(
            pipe,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            &raw mut waiting,
            std::ptr::null_mut(),
        )
    };

    if ok == 0 {
        0
    } else {
        waiting
    }
}

/// Writes all of `bytes` to `handle` as they are. What cannot be written is dropped.
fn write_raw(handle: HANDLE, mut bytes: &[u8]) {
    while !bytes.is_empty() {
        let mut written = 0;

        // SAFETY: `bytes` is valid for its length.
        let ok = unsafe {
            WriteFile(
                handle,
                bytes.as_ptr(),
                bytes.len() as u32,
                &raw mut written,
                std::ptr::null_mut(),
            )
        };

        if ok == 0 || written == 0 {
            return;
        }

        bytes = &bytes[written as usize..];
    }
}

/// Writes `bytes`, UTF-8 text that may end inside a character, to the console `real`. The rest of
/// an unfinished character waits in `carry` for the next write.
fn write_text(real: HANDLE, carry: &mut Vec<u8>, bytes: &[u8]) {
    carry.extend_from_slice(bytes);
    let mut units: Vec<u16> = Vec::with_capacity(carry.len());
    let mut rest: &[u8] = carry;

    loop {
        match std::str::from_utf8(rest) {
            Ok(text) => {
                units.extend(text.encode_utf16());
                rest = &[];

                break;
            }
            Err(error) => {
                let (good, bad) = rest.split_at(error.valid_up_to());

                units.extend(String::from_utf8_lossy(good).encode_utf16());

                match error.error_len() {
                    None => {
                        rest = bad;
                        break;
                    }
                    Some(len) => {
                        units.push(0xFFFD);
                        rest = &bad[len..];
                    }
                }
            }
        }
    }

    let kept = rest.to_vec();

    *carry = kept;
    let mut at = 0;

    while at < units.len() {
        let chunk = &units[at..units.len().min(at + 16 * 1024)];
        let mut written = 0;

        // SAFETY: `chunk` is valid for its length.
        let ok = unsafe {
            WriteConsoleW(
                real,
                chunk.as_ptr().cast(),
                chunk.len() as u32,
                &raw mut written,
                std::ptr::null(),
            )
        };

        if ok == 0 || written == 0 {
            // Not a console after all: the text as bytes.
            write_raw(real, String::from_utf16_lossy(&units[at..]).as_bytes());
            return;
        }

        at += written as usize;
    }
}

/// Writes `text`, a status line or what follows it, to the real standard error.
pub(crate) fn write_status(text: &str) {
    let mut carry = WRITING.lock().unwrap_or_else(PoisonError::into_inner);

    if active() {
        write_text(
            SAVED_ERR.load(Ordering::Relaxed) as HANDLE,
            &mut carry,
            text.as_bytes(),
        );
    } else {
        use std::io::Write;
        let mut err = std::io::stderr().lock();
        let _ = err.write_all(text.as_bytes());
        let _ = err.flush();
    }
}

/// Writes relayed output to the real console.
pub(crate) fn write_relayed(_real: i32, bytes: &[u8]) {
    let mut carry = WRITING.lock().unwrap_or_else(PoisonError::into_inner);

    write_text(REAL.load(Ordering::Relaxed) as HANDLE, &mut carry, bytes);
}

/// Copies what the program writes to the pipe until it ends, or the release says to stop and
/// the pipe is empty.
fn relay(pipe: HANDLE, forward: Forward) {
    let mut buffer = vec![0u8; 16 * 1024];

    loop {
        if STOP.load(Ordering::Acquire) && available(pipe) == 0 {
            return;
        }

        let mut read = 0;

        // SAFETY: the buffer is valid for its length; a pipe handle.
        let ok = unsafe {
            ReadFile(
                pipe,
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                &raw mut read,
                std::ptr::null_mut(),
            )
        };

        if ok == 0 {
            // SAFETY: reads the thread's last error.
            let error = unsafe { GetLastError() };

            // A wait a release cancelled goes round to the check above; the pipe closing, or
            // anything else, ends the relay.
            if error != ERROR_OPERATION_ABORTED {
                return;
            }

            continue;
        }

        if read > 0 {
            forward(0, &buffer[..read as usize]);
        }
    }
}
