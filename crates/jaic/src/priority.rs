//! Running threads below normal priority, for a host that answers someone while it compiles.
//!
//! The language server compiles on its own threads while its editor's thread answers requests.
//! When the compiles fill every core, the editor's thread waits its turn behind them; lowered,
//! they give way to it and still run as fast as before when the cores are free.
//!
//! Best effort: where the system refuses or has no per-thread priority (macOS, the web), a
//! thread keeps its priority.
use std::sync::atomic::{AtomicBool, Ordering};

static BACKGROUND: AtomicBool = AtomicBool::new(false);

/// Lower the threads the compiler starts from now on (the pool's and the parse-ahead
/// workers) as [`lower`] does. Call before the first compile: the pool's threads start once.
pub fn background() {
    BACKGROUND.store(true, Ordering::Relaxed);
}

/// Called first on each thread the compiler starts.
pub(crate) fn started() {
    if BACKGROUND.load(Ordering::Relaxed) {
        lower();
    }
}

/// Lower the calling thread's priority, so it gives way to threads of normal priority.
pub fn lower() {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        // The nice value of one thread (its id as the process): 10 of 19, as `nice` sets.
        let _ = rustix::process::setpriority_process(Some(rustix::thread::gettid()), 10);
    }

    #[cfg(windows)]
    win32::below_normal();
}

#[cfg(windows)]
mod win32 {
    #![allow(unsafe_code)]

    const THREAD_PRIORITY_BELOW_NORMAL: i32 = -1;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> *mut core::ffi::c_void;
        fn SetThreadPriority(thread: *mut core::ffi::c_void, priority: i32) -> i32;
    }

    pub(super) fn below_normal() {
        // SAFETY: `GetCurrentThread` has no preconditions and returns the calling thread's
        // pseudo handle, which is valid for the call it is passed to.
        unsafe {
            SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        }
    }
}
