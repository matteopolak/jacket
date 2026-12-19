//! `-debug_compile_time=stdio` on Windows: the protocol moves to private copies of the standard
//! input and output handles, and the standard output and error handles point at pipes whose
//! contents become `output` events, so nothing the compiler or a program prints can corrupt the
//! stream. The C runtime's descriptors 0, 1 and 2 are pointed the same way, for what native code
//! prints.
#![allow(unsafe_code)]
use std::fs::File;
use std::io::{self, Read};
use std::os::windows::io::{AsRawHandle, FromRawHandle, IntoRawHandle, OwnedHandle};
use std::ptr::null_mut;
use std::sync::Arc;

use jaic::debugger::{Event, Hub, Stream};
use windows_sys::Win32::Foundation::{
    DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::System::Console::{
    GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle,
};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// Forward what `source` yields to the client as output of `stream`.
fn forward(mut source: impl Read, stream: Stream, hub: &Hub) {
    let mut buffer = [0u8; 8192];

    while let Ok(n) = source.read(&mut buffer) {
        if n == 0 {
            break;
        }

        hub.emit(Event::Console {
            stream,
            text: String::from_utf8_lossy(&buffer[..n]).into_owned(),
        });
    }
}

/// The handle behind a standard stream, or why it has none.
fn standard(which: u32) -> io::Result<HANDLE> {
    // SAFETY: `GetStdHandle` reads a process-wide table and takes no pointers.
    let handle = unsafe { GetStdHandle(which) };

    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::other("a standard stream is not open"));
    }

    Ok(handle)
}

/// A private copy of `handle` that no child process inherits.
fn duplicate(handle: HANDLE) -> io::Result<File> {
    let mut copy: HANDLE = null_mut();
    // SAFETY: both processes are this one, `handle` is open, and `copy` is a valid place to
    // store the new handle.
    let made = unsafe {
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

    if made == 0 {
        return Err(io::Error::last_os_error());
    }

    // SAFETY: `DuplicateHandle` made `copy`, and nothing else owns it.
    Ok(File::from(unsafe {
        OwnedHandle::from_raw_handle(copy.cast())
    }))
}

/// A pipe: the end to read and the end to write.
fn pipe() -> io::Result<(File, File)> {
    let (mut read, mut write): (HANDLE, HANDLE) = (null_mut(), null_mut());
    // SAFETY: both places are valid, and no security attributes are given.
    let made = unsafe { CreatePipe(&raw mut read, &raw mut write, std::ptr::null(), 0) };

    if made == 0 {
        return Err(io::Error::last_os_error());
    }

    // SAFETY: `CreatePipe` made both handles, and nothing else owns them.
    unsafe {
        Ok((
            File::from(OwnedHandle::from_raw_handle(read.cast())),
            File::from(OwnedHandle::from_raw_handle(write.cast())),
        ))
    }
}

unsafe extern "C" {
    fn _open_osfhandle(handle: isize, flags: i32) -> i32;
    fn _dup2(from: i32, to: i32) -> i32;
    fn _close(descriptor: i32) -> i32;
}

/// `_O_BINARY`.
const BINARY: i32 = 0x8000;

/// Makes `file`'s handle the standard stream `which` and the C runtime's descriptor `descriptor`
/// (0, 1 or 2), which the runtime keeps a copy of.
fn point(which: u32, descriptor: i32, file: &File) -> io::Result<()> {
    // SAFETY: the handle is open, and the caller keeps it open while the stream uses it.
    if unsafe { SetStdHandle(which, file.as_raw_handle().cast()) } == 0 {
        return Err(io::Error::last_os_error());
    }

    let copy = duplicate(file.as_raw_handle().cast())?.into_raw_handle();
    // SAFETY: the first descriptor takes over `copy`, which nothing else uses; `_dup2` makes
    // `descriptor` another copy of it, and closing the first leaves that one.
    let done = unsafe {
        let first = _open_osfhandle(copy as isize, BINARY);

        if first < 0 {
            return Err(io::Error::last_os_error());
        }

        let done = _dup2(first, descriptor);

        _close(first);
        done
    };

    if done != 0 {
        return Err(io::Error::last_os_error());
    }

    Ok(())
}

/// Move the protocol to private copies of the standard input and output, and point the standard
/// input at nothing and the standard output and error at pipes whose contents become `output`
/// events.
pub(super) fn take_over(hub: Arc<Hub>) -> io::Result<(File, File, Redirect)> {
    let input = duplicate(standard(STD_INPUT_HANDLE)?)?;
    let output = duplicate(standard(STD_OUTPUT_HANDLE)?)?;
    let nothing = File::open("NUL")?;
    let (out_read, out_write) = pipe()?;
    let (err_read, err_write) = pipe()?;

    point(STD_INPUT_HANDLE, 0, &nothing)?;
    point(STD_OUTPUT_HANDLE, 1, &out_write)?;
    point(STD_ERROR_HANDLE, 2, &err_write)?;

    // The standard input stays on `NUL` for the rest of the process.
    let _ = nothing.into_raw_handle();

    let forwarders = [(out_read, Stream::Stdout), (err_read, Stream::Stderr)]
        .into_iter()
        .map(|(read, stream)| {
            let hub = Arc::clone(&hub);

            std::thread::spawn(move || forward(read, stream, &hub))
        })
        .collect();

    Ok((
        input,
        output,
        Redirect {
            forwarders,
            writers: (out_write, err_write),
        },
    ))
}

/// The pipes the standard output and error were pointed at.
pub(super) struct Redirect {
    forwarders: Vec<std::thread::JoinHandle<()>>,
    writers: (File, File),
}

impl Redirect {
    /// Point the standard output and error away from the pipes and wait until everything written
    /// to them has been forwarded.
    pub(super) fn drain(self) {
        use std::io::Write;

        let _ = io::stdout().flush();
        let _ = io::stderr().flush();

        if let Ok(nothing) = File::options().write(true).open("NUL") {
            let _ = point(STD_OUTPUT_HANDLE, 1, &nothing);
            let _ = point(STD_ERROR_HANDLE, 2, &nothing);
            // Left open: the streams name it until the process ends.
            let _ = nothing.into_raw_handle();
        }

        drop(self.writers);

        for forwarder in self.forwarders {
            let _ = forwarder.join();
        }
    }
}
