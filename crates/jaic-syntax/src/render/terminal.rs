//! How wide the terminal behind standard error is.

#[cfg(unix)]
pub(super) use unix::stderr_columns;
#[cfg(windows)]
pub(super) use windows::stderr_columns;

/// Other hosts (WebAssembly) have no terminal to ask.
#[cfg(not(any(unix, windows)))]
pub(super) fn stderr_columns() -> Option<usize> {
    None
}

#[cfg(unix)]
mod unix {
    pub(crate) fn stderr_columns() -> Option<usize> {
        let size = rustix::termios::tcgetwinsize(std::io::stderr()).ok()?;

        (size.ws_col > 0).then_some(usize::from(size.ws_col))
    }
}

#[cfg(windows)]
mod windows {
    use windows_sys::Win32::System::Console::{
        CONSOLE_SCREEN_BUFFER_INFO, GetConsoleScreenBufferInfo, GetStdHandle, STD_ERROR_HANDLE,
    };

    #[expect(unsafe_code, reason = "the console's size is only in the Win32 API")]
    pub(crate) fn stderr_columns() -> Option<usize> {
        // SAFETY: both calls only read the handle, and `info` is a plain struct that is written
        // before it is read.
        unsafe {
            let mut info: CONSOLE_SCREEN_BUFFER_INFO = std::mem::zeroed();

            if GetConsoleScreenBufferInfo(GetStdHandle(STD_ERROR_HANDLE), &raw mut info) == 0 {
                return None;
            }

            let columns = info.srWindow.Right - info.srWindow.Left + 1;

            usize::try_from(columns).ok().filter(|columns| *columns > 0)
        }
    }
}
