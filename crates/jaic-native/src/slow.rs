//! The functions a code generator of our own spent longest on, for `-timings_raw`. One huge
//! generated function shows up here: its register allocation can take longer than all the rest.
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// How many functions [`slowest`] keeps.
const KEPT: usize = 5;

/// A function a backend spent long on.
#[derive(Clone, Debug)]
pub struct SlowFunction {
    pub seconds: f64,
    /// IR instructions in its body.
    pub instructions: usize,
    pub name: String,
}

static TRACKED: AtomicBool = AtomicBool::new(false);
static SLOWEST: Mutex<Vec<SlowFunction>> = Mutex::new(Vec::new());

/// Starts timing each function a backend compiles, for [`slowest`].
pub fn track() {
    TRACKED.store(true, Ordering::Relaxed);
}

/// When to time a function from: `None` unless [`track`] asked for it.
pub fn start() -> Option<Instant> {
    TRACKED.load(Ordering::Relaxed).then(Instant::now)
}

/// Records the function compiled since `started`; `name` is asked only when it is among the
/// slowest so far.
pub fn record(started: Instant, instructions: usize, name: impl FnOnce() -> String) {
    let seconds = started.elapsed().as_secs_f64();
    let mut slowest = SLOWEST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    if slowest.len() == KEPT && slowest.last().is_some_and(|f| f.seconds >= seconds) {
        return;
    }

    slowest.push(SlowFunction {
        seconds,
        instructions,
        name: name(),
    });
    slowest.sort_by(|a, b| b.seconds.total_cmp(&a.seconds));
    slowest.truncate(KEPT);
}

/// The functions compiled since [`track`] that took longest, slowest first.
pub fn slowest() -> Vec<SlowFunction> {
    SLOWEST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}
