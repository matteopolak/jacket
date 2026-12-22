//! What an interpreted program writes to its standard output or error when that is a Windows
//! console: the text goes to the console as UTF-16, so any code page shows it, and invalid bytes
//! show as U+FFFD, as a compiled program's writes do. The standard library's writer would fail on
//! the first invalid byte and take no more of the piece.
#![allow(unsafe_code)]

use std::sync::{Mutex, PoisonError};

use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::System::Console::{
    GetConsoleMode, GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE, WriteConsoleW,
};

/// The start of a character each stream has half written, for standard output and error.
static CARRY: Mutex<[Vec<u8>; 2]> = Mutex::new([Vec::new(), Vec::new()]);

/// Writes `bytes` to the console behind the standard output, or error with `to_stderr`. `false`
/// when that stream is not a console, and nothing is written.
pub(super) fn write(bytes: &[u8], to_stderr: bool) -> bool {
    let which = if to_stderr {
        STD_ERROR_HANDLE
    } else {
        STD_OUTPUT_HANDLE
    };

    // SAFETY: `GetStdHandle` takes a constant and returns a handle or null.
    let handle = unsafe { GetStdHandle(which) };
    let mut mode = 0;

    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return false;
    }

    // SAFETY: `mode` is valid for the write.
    if unsafe { GetConsoleMode(handle, &raw mut mode) } == 0 {
        return false;
    }

    let mut carry = CARRY.lock().unwrap_or_else(PoisonError::into_inner);
    let units = crate::console_text::utf16(&mut carry[usize::from(to_stderr)], bytes);
    let mut at = 0;

    while at < units.len() {
        let chunk = &units[at..units.len().min(at + 16 * 1024)];
        let mut written = 0;

        // SAFETY: `chunk` is valid for its length.
        let ok = unsafe {
            WriteConsoleW(
                handle,
                chunk.as_ptr().cast(),
                chunk.len() as u32,
                &raw mut written,
                std::ptr::null(),
            )
        };

        // A console that takes no more drops the rest, as a stream the program cannot write does.
        if ok == 0 || written == 0 {
            break;
        }

        at += written as usize;
    }

    true
}
