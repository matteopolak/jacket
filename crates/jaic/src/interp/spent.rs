//! How long compile-time code has run (`-timings_raw`'s `interp`).
//!
//! The clock of a thread runs while its interpreter executes compile-time code. It stands still
//! while that code waits for the compiler: for a body it calls (`resume_for_compiler` goes on), or
//! for a step of a workspace it created. Compile-time code of the workspace counts itself, so no
//! moment counts twice.
use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use crate::platform::Stopwatch;

static NANOS: AtomicU64 = AtomicU64::new(0);
static CALLS: AtomicU64 = AtomicU64::new(0);

thread_local! {
    /// When this thread's compile-time code last went on, while it runs.
    static SINCE: Cell<Option<Stopwatch>> = const { Cell::new(None) };
}

/// Puts the clock back as it was when dropped.
pub(crate) struct Restore {
    running: bool,
}

/// Wall time compile-time code has spent running so far on every thread, without what the
/// compiler did meanwhile, and how many outermost calls that took.
pub fn compile_time_spent() -> (Duration, u64) {
    (
        Duration::from_nanos(NANOS.load(Ordering::Relaxed)),
        CALLS.load(Ordering::Relaxed),
    )
}

/// An outermost call of compile-time code begins.
pub(super) fn call_begins() -> Restore {
    CALLS.fetch_add(1, Ordering::Relaxed);
    code_runs()
}

/// Compile-time code runs until the result is dropped.
pub(super) fn code_runs() -> Restore {
    switch(true)
}

/// The compiler works until the result is dropped, whatever ran before.
pub(crate) fn compiler_works() -> Restore {
    switch(false)
}

fn switch(run: bool) -> Restore {
    Restore {
        running: set(run),
    }
}

/// Starts or stops this thread's clock; returns whether it was running.
fn set(run: bool) -> bool {
    let since = SINCE.replace(run.then(Stopwatch::start));

    if let Some(since) = since {
        NANOS.fetch_add(since.elapsed().as_nanos() as u64, Ordering::Relaxed);
    }

    since.is_some()
}

impl Drop for Restore {
    fn drop(&mut self) {
        set(self.running);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running() -> bool {
        SINCE.get().is_some()
    }

    #[test]
    fn the_clock_stands_still_while_the_compiler_works() {
        assert!(!running());

        {
            let _run = code_runs();

            assert!(running());

            {
                let _step = compiler_works();

                assert!(!running());

                {
                    let _inner = code_runs();

                    assert!(running());
                }

                assert!(!running());
            }

            assert!(running());
        }

        assert!(!running());
    }
}
