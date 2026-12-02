//! The C runtime's process exits: a hook run at `exit`, and leaving at once.
// Foreign code: `atexit` and `_exit`.
#![allow(unsafe_code)]

/// Runs `hook` when the process calls `exit` (or returns from `main`), after the hooks
/// registered before it. Returns whether the C runtime took it.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn at_exit(hook: extern "C" fn()) -> bool {
    unsafe extern "C" {
        fn atexit(hook: extern "C" fn()) -> i32;
    }

    // SAFETY: `hook` is an `extern "C"` function, which has no captured state and lives as long
    // as the process.
    unsafe { atexit(hook) == 0 }
}

/// Ends the process with status `code` at once: no exit hooks, no flushing, no unwinding. A
/// process forked by compile-time code leaves this way, so the parent's cleanup does not run twice.
pub(super) fn exit_now(code: i32) -> ! {
    #[cfg(unix)]
    {
        unsafe extern "C" {
            fn _exit(code: i32) -> !;
        }

        // SAFETY: `_exit` ends the process at once, without unwinding, and accepts any status.
        unsafe { _exit(code) }
    }
    #[cfg(not(unix))]
    std::process::exit(code)
}
