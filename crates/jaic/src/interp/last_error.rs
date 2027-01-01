//! The program's own `GetLastError` / `errno`, kept through the interpreter's work.
//!
//! The error value is per thread and shared with the interpreter itself: the program calls a
//! foreign procedure that fails, and its next step reads the code. If the interpreter does any
//! system call of its own in between, it overwrites that code. Making a procedure's frame on its
//! first call is such a moment (even reading an environment variable sets `ERROR_ENVVAR_NOT_FOUND` on
//! Windows), so `keep` guards it.
// Foreign code: the thread's errno and last-error slots.
#![allow(unsafe_code)]

/// Restores the calling thread's last-error value to what it is now when dropped.
pub(super) fn keep() -> impl Drop {
    Saved(get())
}

/// Runs `work` and leaves the calling thread's last-error value as it was before.
#[cfg(test)]
fn preserving<T>(work: impl FnOnce() -> T) -> T {
    let _restore = keep();
    work()
}

struct Saved(u32);

impl Drop for Saved {
    fn drop(&mut self) {
        set(self.0);
    }
}

pub(super) use os::{get, set};

// Windows only: there the value is reachable only through `SetLastError`/`GetLastError`, which
// are native calls, so what the last call left is the program's value. A POSIX program writes
// `errno` through its address (`set_errno`), so a saved copy would undo its own writes.
#[cfg(windows)]
pub(super) mod program {
    use super::{get, set};

    thread_local! {
        /// What the program's last native call on this OS thread left, once it has made one.
        static PROGRAM: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
    }

    /// Records the value a native call of the program just left. Call it right after the call
    /// returns.
    pub(in crate::interp) fn save() {
        PROGRAM.with(|program| program.set(Some(get())));
    }

    /// Puts back the value the program's last native call left, hiding the interpreter's own
    /// system calls since then (a symbol lookup, a page probe, taking the baton). Call it right
    /// before the next native call and when control returns to the program.
    pub(in crate::interp) fn restore() {
        if let Some(code) = PROGRAM.with(std::cell::Cell::get) {
            set(code);
        }
    }
}

// A program built for another POSIX C library keeps its `errno` in a cell of its own, in its
// own numbers (`posix::native`). While one of its native calls runs, this holds that value in
// the host's numbers: handed to the call, then what the call left.
#[cfg(unix)]
pub(super) mod program {
    use super::{get, set};
    use crate::interp::errno::HostErrno;

    thread_local! {
        static TRANSLATED: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
    }

    /// The next native call on this thread starts with `errno` set to the host's error `code`,
    /// and what it leaves is kept for `take_translated`.
    pub(in crate::interp) fn translate_next(code: HostErrno) {
        TRANSLATED.set(Some(code.0));
    }

    /// The `errno` the native call after `translate_next` left, in the host's numbers.
    pub(in crate::interp) fn take_translated() -> Option<HostErrno> {
        TRANSLATED.take().map(HostErrno)
    }

    /// Records the value a native call of the program just left. Call it right after the call
    /// returns.
    pub(in crate::interp) fn save() {
        if TRANSLATED.get().is_some() {
            TRANSLATED.set(Some(get()));
        }
    }

    /// Puts back the value the program's last native call left, hiding the interpreter's own
    /// system calls since then (a symbol lookup, a page probe, taking the baton). Call it right
    /// before the next native call and when control returns to the program.
    pub(in crate::interp) fn restore() {
        if let Some(code) = TRANSLATED.get() {
            set(code);
        }
    }
}

#[cfg(windows)]
mod os {
    use windows_sys::Win32::Foundation::{GetLastError, SetLastError};

    pub(in crate::interp) fn get() -> u32 {
        // SAFETY: GetLastError only reads the calling thread's error slot.
        unsafe { GetLastError() }
    }

    pub(in crate::interp) fn set(code: u32) {
        // SAFETY: SetLastError only writes the calling thread's error slot.
        unsafe { SetLastError(code) }
    }
}

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "freebsd",
    target_os = "linux",
    target_os = "android"
))]
mod os {
    unsafe extern "C" {
        #[cfg_attr(
            any(target_os = "linux", target_os = "android"),
            link_name = "__errno_location"
        )]
        #[cfg_attr(
            not(any(target_os = "linux", target_os = "android")),
            link_name = "__error"
        )]
        fn errno_location() -> *mut i32;
    }

    pub(in crate::interp) fn get() -> u32 {
        // SAFETY: the location is the calling thread's own `errno`.
        unsafe { *errno_location() as u32 }
    }

    pub(in crate::interp) fn set(code: u32) {
        // SAFETY: as in `get`.
        unsafe { *errno_location() = code as i32 }
    }
}

#[cfg(not(any(
    windows,
    target_os = "macos",
    target_os = "ios",
    target_os = "freebsd",
    target_os = "linux",
    target_os = "android"
)))]
mod os {
    pub(in crate::interp) fn get() -> u32 {
        0
    }

    pub(in crate::interp) fn set(_code: u32) {
    }
}

#[cfg(all(
    test,
    any(
        windows,
        target_os = "macos",
        target_os = "linux",
        target_os = "freebsd"
    )
))]
mod tests {
    use super::*;

    #[test]
    fn the_error_value_survives_work_that_changes_it() {
        set(2);
        let seen = preserving(|| {
            set(203);
            // The kind of call that reset it: a failed environment lookup.
            let _ = jacket_config::env::for_program("LAST_ERROR_TEST_UNSET");
            get()
        });

        assert_ne!(
            seen, 2,
            "the work must be able to overwrite it for this to test anything"
        );
        assert_eq!(get(), 2);
    }
}
