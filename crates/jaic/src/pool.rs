//! The compiler's one thread pool, for CPU-bound fork-join work.
//!
//! Scanning function bodies, generating code units and linting files in parallel all borrow
//! threads from here instead of starting their own, so the machine is never asked for more than
//! one pool's worth at once. The size is [`configure`]d once (the `-threads` flag, or a tool's own
//! job count) and defaults to the core count.
//!
//! Not on the pool, on purpose: the parse-ahead workers (`parse_ahead.rs`), which wait on a
//! condition variable for the crawl to find files and would hold pool threads idle; and the
//! interpreter's threads, which are Jai program threads (`interp/threads.rs`).
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use rayon::{ThreadPool, ThreadPoolBuilder};

/// The size [`configure`] set, 0 until then.
static CONFIGURED: AtomicUsize = AtomicUsize::new(0);

static POOL: OnceLock<ThreadPool> = OnceLock::new();

/// Checking and code generation recurse on the syntax tree and the IR, so pool threads get the
/// compiler's large stack (address space only; pages are touched as needed).
/// A 32-bit compiler has less address space than that for all its threads, so they get less.
const WORKER_STACK: usize = if usize::BITS < 64 {
    32 << 20
} else {
    1 << 30
};

/// Set how many threads the pool has. Ignored once the pool exists (the first [`get`]).
pub fn configure(threads: usize) {
    CONFIGURED.store(threads.max(1), Ordering::Relaxed);
}

/// The pool's size: what was configured, else `-threads`, else the number of cores.
pub fn threads() -> usize {
    let configured = CONFIGURED.load(Ordering::Relaxed);

    if configured != 0 {
        return configured;
    }

    crate::knobs::get().threads.map_or_else(cores, |n| n.max(1))
}

/// The number of cores, 1 where the platform cannot say (and on WebAssembly).
pub fn cores() -> usize {
    std::thread::available_parallelism().map_or(1, std::num::NonZero::get)
}

/// The pool, started on first use.
///
/// # Panics
/// When the operating system refuses to start any thread.
pub fn get() -> &'static ThreadPool {
    POOL.get_or_init(|| {
        ThreadPoolBuilder::new()
            .num_threads(threads())
            .stack_size(WORKER_STACK)
            .thread_name(|i| format!("jaic-pool-{i}"))
            .start_handler(|_| crate::priority::started())
            .build()
            .expect("start the compiler's thread pool")
    })
}

/// Run `task(0)` to `task(count - 1)` on the pool while `local` runs on the calling thread
/// (work that must stay there, such as using a value that cannot cross threads); returns the
/// tasks' results in order once all are done and `local` has returned.
///
/// A task that panics panics here too, after the others finish.
pub fn units<R: Send>(
    count: usize,
    task: impl Fn(usize) -> R + Sync,
    local: impl FnOnce(),
) -> Vec<R> {
    let slots: Vec<std::sync::Mutex<Option<R>>> =
        (0..count).map(|_| std::sync::Mutex::new(None)).collect();

    get().in_place_scope(|scope| {
        for (index, slot) in slots.iter().enumerate() {
            let task = &task;

            scope.spawn(move |_| {
                let result = task(index);

                *slot
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(result);
            });
        }

        local();
    });
    slots
        .into_iter()
        .map(|slot| {
            slot.into_inner()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .expect("the scope ran every task")
        })
        .collect()
}

/// Run `task(0)` to `task(count - 1)` on the pool and hand each result to `consume` on the
/// calling thread, in order, as soon as it and every result before it is ready. Unlike
/// [`units`], which keeps every result until the last task is done, only the results that
/// finished ahead of their turn wait.
///
/// `consume` stops at its first error, which is returned once the running tasks have finished.
/// Called from a pool thread, which may not wait for the others, it consumes after they are all
/// done. A task that panics panics here too, once the results before it are consumed.
///
/// ```
/// let mut sum = 0;
/// let mut seen = Vec::new();
///
/// jaic::pool::units_in_order(
///     4,
///     |i| i * 10,
///     |n| {
///         seen.push(n);
///         sum += n;
///         Ok::<(), ()>(())
///     },
/// )
/// .unwrap();
/// assert_eq!(seen, [0, 10, 20, 30]);
/// assert_eq!(sum, 60);
/// ```
///
/// # Errors
/// What `consume` returned first.
pub fn units_in_order<R: Send, E>(
    count: usize,
    task: impl Fn(usize) -> R + Sync,
    mut consume: impl FnMut(R) -> Result<(), E>,
) -> Result<(), E> {
    use std::sync::{Condvar, Mutex, PoisonError};

    type Slot<R> = Option<std::thread::Result<R>>;

    let ready: (Mutex<Vec<Slot<R>>>, Condvar) = (
        Mutex::new((0..count).map(|_| None).collect()),
        Condvar::new(),
    );
    let pool = get();
    let mut next = 0;
    let mut outcome = Ok(());
    let mut panicked = None;
    let take = |index: usize, wait: bool| -> Option<std::thread::Result<R>> {
        let mut slots = ready.0.lock().unwrap_or_else(PoisonError::into_inner);

        while wait && slots[index].is_none() {
            slots = ready.1.wait(slots).unwrap_or_else(PoisonError::into_inner);
        }

        slots[index].take()
    };
    // Settles one result: consumes it, or keeps its panic.
    let mut settle = |result: std::thread::Result<R>| match result {
        Ok(value) => consume(value).map_err(Some),
        Err(payload) => {
            panicked = Some(payload);
            Err(None)
        }
    };
    let blocking = pool.current_thread_index().is_none();

    pool.in_place_scope(|scope| {
        for index in 0..count {
            let (task, ready) = (&task, &ready);

            scope.spawn(move |_| {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| task(index)));

                ready.0.lock().unwrap_or_else(PoisonError::into_inner)[index] = Some(result);
                ready.1.notify_all();
            });
        }

        while blocking && next < count && outcome.is_ok() {
            if let Some(result) = take(next, true)
                && let Err(error) = settle(result)
            {
                outcome = Err(error);
            }

            next += 1;
        }
    });

    while next < count && outcome.is_ok() {
        if let Some(result) = take(next, false)
            && let Err(error) = settle(result)
        {
            outcome = Err(error);
        }

        next += 1;
    }

    if let Some(payload) = panicked {
        std::panic::resume_unwind(payload);
    }

    match outcome {
        Err(Some(error)) => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_are_consumed_in_order_whatever_order_they_finish() {
        let mut seen = Vec::new();

        units_in_order(
            64,
            |i| {
                // Early tasks take longest.
                std::thread::sleep(std::time::Duration::from_micros((64 - i as u64) * 20));
                i
            },
            |i| {
                seen.push(i);
                Ok::<(), ()>(())
            },
        )
        .unwrap();

        assert_eq!(seen, (0..64).collect::<Vec<_>>());
    }

    #[test]
    fn the_first_error_stops_the_consuming_and_comes_back() {
        let mut seen = Vec::new();
        let result = units_in_order(
            10,
            |i| i,
            |i| {
                seen.push(i);

                if i == 3 {
                    Err(i)
                } else {
                    Ok(())
                }
            },
        );

        assert_eq!(result, Err(3));
        assert_eq!(seen, [0, 1, 2, 3]);
    }

    #[test]
    #[should_panic(expected = "task five")]
    fn a_panicking_task_panics_the_caller_without_a_hang() {
        let _ = units_in_order(
            8,
            |i| {
                assert!(i != 5, "task five");
                i
            },
            |_| Ok::<(), ()>(()),
        );
    }
}
