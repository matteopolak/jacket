//! Lets an editor ask a check that is under way to stop.
//!
//! A check runs under a [`Stop`]: the one its thread [`install`]ed, or the process's own when it
//! installed none. A program checked on a thread of its own can then be stopped without stopping
//! the checks of other threads.
//!
//! The owner [`arm`]s a check it can start again later and [`Stop::request`]s a stop when the
//! check is no longer wanted. The type checker asks [`should_stop`] before each procedure body
//! and, when it says yes, fails that body at once: the check ends through its ordinary error
//! returns, and [`disarm`] tells the caller the result is not to be used. Nothing is armed in
//! the compiler's own command line, where the question stays cheap: a flag that stays clear.
use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering::Relaxed};

const ARMED: u8 = 1;
const REQUESTED: u8 = 2;
const FIRED: u8 = 4;
/// The stop asked for is an edit's.
const EDITED: u8 = 8;

/// The stop flags of the checks run under it.
#[derive(Debug, Default)]
pub struct Stop(AtomicU8);

impl Stop {
    /// Asks (`true`) a check armed under this to stop, or clears the request (`false`).
    pub fn request(&self, stop: bool) {
        if stop {
            self.0.fetch_or(REQUESTED, Relaxed);
        } else {
            self.0.fetch_and(!(REQUESTED | EDITED), Relaxed);
        }
    }

    /// Whether a stop was asked for.
    pub fn requested(&self) -> bool {
        self.0.load(Relaxed) & REQUESTED != 0
    }
}

/// The stop of threads that installed none.
static PROCESS: Stop = Stop(AtomicU8::new(0));

thread_local! {
    static EDITS_ONLY: Cell<bool> = const { Cell::new(false) };
    static INSTALLED: RefCell<Option<Arc<Stop>>> = const { RefCell::new(None) };
}

/// Checks on this thread run under `stop` from now on (`None`: the process's).
pub fn install(stop: Option<Arc<Stop>>) {
    INSTALLED.with(|installed| *installed.borrow_mut() = stop);
}

fn with<R>(f: impl FnOnce(&Stop) -> R) -> R {
    INSTALLED.with(|installed| match &*installed.borrow() {
        Some(stop) => f(stop),
        None => f(&PROCESS),
    })
}

/// Questions left before an armed check is stopped (0: no countdown). For tests, which need a
/// check to stop in the middle.
static COUNTDOWN: AtomicU32 = AtomicU32::new(0);

/// Stops the next armed check at its `polls`-th question, as if input had arrived then.
#[doc(hidden)]
pub fn stop_after(polls: u32) {
    COUNTDOWN.store(polls, Relaxed);
}

/// Asks for a stop because the text checked was edited: it also stops the checks of a thread
/// that [`only_edits_stop`].
pub fn edit_arrived() {
    with(|stop| stop.0.fetch_or(REQUESTED | EDITED, Relaxed));
}

/// Whether checks on this thread go on through every stop but an edit's, as work that was
/// given up too often does. Returns what it was before.
pub fn only_edits_stop(only: bool) -> bool {
    EDITS_ONLY.replace(only)
}

/// Allows a stop to take effect.
pub fn arm() {
    with(|stop| {
        stop.0.store(
            ARMED | (stop.0.load(Relaxed) & (REQUESTED | EDITED)),
            Relaxed,
        );
    });
}

/// Ends the armed span. True when a check noticed a stop request while it was armed: whatever it
/// produced is incomplete.
pub fn disarm() -> bool {
    with(|stop| stop.0.fetch_and(!(ARMED | FIRED), Relaxed) & FIRED != 0)
}

/// Asks (`true`) the check armed under this thread's stop to stop, or clears the request.
pub fn request(stop: bool) {
    with(|s| s.request(stop));
}

/// Whether a stop is asked of this thread's checks, armed or not.
pub fn requested() -> bool {
    with(Stop::requested)
}

/// Whether the armed check has been asked to stop; once true it stays true until [`disarm`], so
/// the first caller to notice and every one after it agree.
#[inline]
pub fn should_stop() -> bool {
    with(|stop| {
        let state = stop.0.load(Relaxed);
        let edits_only = EDITS_ONLY.get();
        let asked = ARMED
            | if edits_only {
                EDITED
            } else {
                REQUESTED
            };

        if state & asked != asked && state & FIRED == 0 {
            // Only an armed check counts down, so the unarmed path stays one load.
            if state & ARMED == 0
                || edits_only
                || COUNTDOWN.load(Relaxed) == 0
                || COUNTDOWN.fetch_sub(1, Relaxed) != 1
            {
                return false;
            }
        }

        stop.0.fetch_or(FIRED, Relaxed);
        true
    })
}

/// Whether a stoppable check is under way.
pub fn armed() -> bool {
    with(|stop| stop.0.load(Relaxed) & ARMED != 0)
}

/// Whether a stop has been noticed in the armed span: callers stop starting work.
pub fn fired() -> bool {
    with(|stop| stop.0.load(Relaxed) & FIRED != 0)
}

/// Runs `f` where no stop takes effect, with the armed span as it was afterwards: for work
/// that is quick but leaves what it changed half done when cut off. A stop asked for meanwhile
/// is noticed after it.
pub fn shielded<T>(f: impl FnOnce() -> T) -> T {
    let held = with(|stop| stop.0.fetch_and(!(ARMED | FIRED), Relaxed) & (ARMED | FIRED));
    let out = f();

    with(|stop| stop.0.fetch_or(held, Relaxed));
    out
}
