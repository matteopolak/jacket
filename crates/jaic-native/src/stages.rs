//! Where code generation spends its time, by stage, for `-timings_raw`.
//!
//! Every backend splits its work the same way ([`Stage`]): building its own IR from jaic's IR,
//! the optimizer, turning that IR into machine code and an object, and the per-unit work around
//! them. Code generation runs in parallel units, so each stage has two numbers ([`StageTime`]):
//! its `span`, from the first moment any unit was in it to the last, and its `summed` time, the
//! time every unit spent in it added up (the CPU time it took, when units don't wait for a core).
//!
//! A backend wraps each piece of work in [`time`]. The driver calls [`take`] after code
//! generation. A backend opened as a library (`backend.rs`) has its own copy of these counters
//! and hands its totals back with the reply, which the driver adds with [`merge`].
//!
//! ```
//! use jaic_native::stages::{self, Stage};
//!
//! let sum = stages::time(Stage::Lower, || 2 + 2);
//! let totals = stages::take();
//!
//! assert_eq!(sum, 4);
//! assert_eq!(totals[Stage::Lower as usize].calls, 1);
//! assert_eq!(stages::take()[Stage::Lower as usize].calls, 0);
//! ```
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// One stage of code generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Building the backend's IR from jaic's: an LLVM module, or Cranelift functions.
    Lower,
    /// The backend's optimizer (LLVM's pass pipeline; nothing in an unoptimized build).
    Optimize,
    /// The backend's own step from its IR to an object: LLVM's code generator, `direct`'s
    /// lowering, or Cranelift's compiler and object writer.
    Emit,
    /// The rest of each unit: setting up and tearing down modules, verifying and declaring,
    /// writing files.
    Unit,
}

impl Stage {
    /// Every stage, in report order.
    pub const ALL: [Stage; 4] = [Stage::Lower, Stage::Optimize, Stage::Emit, Stage::Unit];

    /// The stage's name in `-timings_raw` reports.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Stage::Lower => "lower",
            Stage::Optimize => "optimize",
            Stage::Emit => "emit",
            Stage::Unit => "unit",
        }
    }
}

/// The time code generation spent in one stage.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct StageTime {
    /// Seconds from the first start to the last end of the stage, over all units.
    pub span: f64,
    /// Seconds spent in the stage, added up over every unit and thread.
    pub summed: f64,
    /// How many times the stage ran.
    pub calls: u64,
}

/// One [`StageTime`] per [`Stage`], indexed by `Stage as usize`.
pub type Totals = [StageTime; 4];

/// A stage's counters while code generation runs, in nanoseconds from [`base`].
struct Live {
    summed: AtomicU64,
    first: AtomicU64,
    last: AtomicU64,
    calls: AtomicU64,
}

impl Live {
    const fn new() -> Self {
        Live {
            summed: AtomicU64::new(0),
            first: AtomicU64::new(u64::MAX),
            last: AtomicU64::new(0),
            calls: AtomicU64::new(0),
        }
    }
}

static LIVE: [Live; 4] = [Live::new(), Live::new(), Live::new(), Live::new()];

/// Totals a backend library reported, added by [`merge`].
static MERGED: Mutex<Totals> = Mutex::new(
    [StageTime {
        span: 0.0,
        summed: 0.0,
        calls: 0,
    }; 4],
);

fn base() -> Instant {
    static BASE: OnceLock<Instant> = OnceLock::new();
    *BASE.get_or_init(Instant::now)
}

fn now() -> u64 {
    u64::try_from(base().elapsed().as_nanos()).unwrap_or(u64::MAX)
}

/// Run `f` and count its time to `stage`.
pub fn time<T>(stage: Stage, f: impl FnOnce() -> T) -> T {
    let start = now();
    let result = f();
    let end = now();

    add(stage, start, end, end - start);
    result
}

/// Count `busy` to `stage` for work that started at `started` and ends now, when the stage's
/// time is not one piece (a unit's own work around the other stages).
pub fn record(stage: Stage, started: Instant, busy: Duration) {
    let start = u64::try_from(started.saturating_duration_since(base()).as_nanos()).unwrap_or(0);

    add(
        stage,
        start,
        now(),
        u64::try_from(busy.as_nanos()).unwrap_or(u64::MAX),
    );
}

fn add(stage: Stage, start: u64, end: u64, busy: u64) {
    let live = &LIVE[stage as usize];

    live.summed.fetch_add(busy, Ordering::Relaxed);
    live.first.fetch_min(start, Ordering::Relaxed);
    live.last.fetch_max(end, Ordering::Relaxed);
    live.calls.fetch_add(1, Ordering::Relaxed);
}

/// The totals since the last call, including what [`merge`] added; the counters start again
/// from zero.
pub fn take() -> Totals {
    let mut totals = std::mem::take(&mut *MERGED.lock().unwrap_or_else(PoisonError::into_inner));

    for (live, total) in LIVE.iter().zip(&mut totals) {
        let first = live.first.swap(u64::MAX, Ordering::Relaxed);
        let last = live.last.swap(0, Ordering::Relaxed);
        let calls = live.calls.swap(0, Ordering::Relaxed);
        let summed = live.summed.swap(0, Ordering::Relaxed);

        if calls > 0 {
            total.span += last.saturating_sub(first) as f64 / 1e9;
            total.summed += summed as f64 / 1e9;
            total.calls += calls;
        }
    }

    totals
}

/// Add totals measured elsewhere (a backend library's) to the next [`take`].
pub fn merge(other: &Totals) {
    let mut merged = MERGED.lock().unwrap_or_else(PoisonError::into_inner);

    for (total, other) in merged.iter_mut().zip(other) {
        total.span += other.span;
        total.summed += other.summed;
        total.calls += other.calls;
    }
}
