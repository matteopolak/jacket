//! Counts of repeated front-end work, for `-timings_raw` and for tests that must not depend on
//! wall time. Each count is the same on every run of the same program.

use std::sync::atomic::{AtomicU64, Ordering};

/// A count of one kind of front-end work.
pub struct Counter(AtomicU64);

impl Counter {
    const fn new() -> Self {
        Self(AtomicU64::new(0))
    }

    /// Count one more.
    pub fn bump(&self) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }

    /// The count so far.
    pub fn get(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

/// Times a pending top-level item (`#if`, `#insert`, a generated declaration) was expanded,
/// first attempts and retries alike.
pub static PENDING_EXPANSIONS: Counter = Counter::new();

/// Times the type table was rebuilt.
pub static TYPE_TABLE_PASSES: Counter = Counter::new();

/// Struct layouts begun, finished or not: one that fails and is asked for again counts each time.
pub static STRUCT_LAYOUTS: Counter = Counter::new();

/// Struct layouts that failed.
pub static STRUCT_LAYOUT_FAILURES: Counter = Counter::new();

/// Times a waiting conditional was tested for being a plain `#if` to decide ahead of ordinary expansion.
pub static PLAIN_IF_CHECKS: Counter = Counter::new();

/// `jaic-stat: <name> <count>` lines' contents, in the order they print.
pub fn all() -> [(&'static str, u64); 5] {
    [
        ("pending-expansions", PENDING_EXPANSIONS.get()),
        ("type-table-passes", TYPE_TABLE_PASSES.get()),
        ("struct-layouts", STRUCT_LAYOUTS.get()),
        ("struct-layout-failures", STRUCT_LAYOUT_FAILURES.get()),
        ("plain-if-checks", PLAIN_IF_CHECKS.get()),
    ]
}
