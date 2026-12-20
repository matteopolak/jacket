//! Where the time of a build program's workspaces went.
//!
//! A build program drives the workspaces it creates one step at a time (`build::drive::step`);
//! each step is a [`span`]. While a span is open, the time goes to that workspace and to the
//! phase [`super::enter`] has set: parsing, checking or compile-time code. Time outside every span
//! is the build program's own. The ledger is only kept while a status is shown, like the other
//! counters.
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use super::{PHASE, PHASES, Phase, live};

/// Seconds one workspace took, by what the compiler was doing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorkspaceTime {
    pub name: String,
    /// Reading and parsing sources.
    pub parse: f64,
    /// Everything else of the front end: semantic analysis and lowering to IR.
    pub check: f64,
    /// Compile-time code that ran in the workspace.
    pub run: f64,
}

impl WorkspaceTime {
    /// All the workspace's time.
    pub fn total(&self) -> f64 {
        self.parse + self.check + self.run
    }
}

/// The spans that are open, innermost last, and the time of every workspace seen.
#[derive(Debug)]
struct Ledger {
    open: Vec<usize>,
    /// By workspace id, in the order the workspaces were first stepped.
    rows: Vec<(i64, WorkspaceTime)>,
    since: Option<Instant>,
    /// When each outermost span began and ended; the last has no end as long as it is open.
    spans: Vec<(Instant, Option<Instant>)>,
}

impl Ledger {
    const fn new() -> Ledger {
        Ledger {
            open: Vec::new(),
            rows: Vec::new(),
            since: None,
            spans: Vec::new(),
        }
    }

    /// Adds the time since the last change to the innermost open workspace's `phase`.
    fn charge(&mut self, phase: Phase, now: Instant) {
        let before = self.since.replace(now);

        let (Some(&row), Some(before)) = (self.open.last(), before) else {
            return;
        };
        let seconds = (now - before).as_secs_f64();
        let time = &mut self.rows[row].1;

        match phase {
            Phase::Parsing => time.parse += seconds,
            Phase::Running => time.run += seconds,
            Phase::Program => {}
            _ => time.check += seconds,
        }
    }

    fn open(&mut self, id: i64, name: &str, phase: Phase, now: Instant) {
        self.charge(phase, now);

        let row = if let Some(row) = self.rows.iter().position(|(known, _)| *known == id) {
            row
        } else {
            self.rows.push((
                id,
                WorkspaceTime {
                    name: name.to_string(),
                    ..WorkspaceTime::default()
                },
            ));
            self.rows.len() - 1
        };

        if self.open.is_empty() {
            self.spans.push((now, None));
        }

        self.open.push(row);
    }

    fn close(&mut self, phase: Phase, now: Instant) {
        self.charge(phase, now);
        self.open.pop();

        if self.open.is_empty()
            && let Some(span) = self.spans.last_mut()
        {
            span.1 = Some(now);
        }
    }
}

static LEDGER: Mutex<Ledger> = Mutex::new(Ledger::new());

/// How many spans are open: zero is one relaxed load for everything that changes the phase.
static OPEN: AtomicUsize = AtomicUsize::new(0);

fn ledger() -> std::sync::MutexGuard<'static, Ledger> {
    LEDGER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn current() -> Phase {
    PHASES
        .get(PHASE.load(Ordering::Relaxed) as usize)
        .copied()
        .unwrap_or(Phase::Checking)
}

/// Called before the phase changes: the time so far belongs to the phase that is ending.
#[inline]
pub(super) fn phase_changing() {
    if OPEN.load(Ordering::Relaxed) != 0 {
        ledger().charge(current(), Instant::now());
    }
}

/// Ends its span when dropped.
#[must_use]
pub struct Span {
    timed: bool,
    observed: bool,
}

impl Drop for Span {
    fn drop(&mut self) {
        if self.timed {
            ledger().close(current(), Instant::now());
            OPEN.fetch_sub(1, Ordering::Relaxed);
        }

        if self.observed {
            super::observe::stepped();
        }
    }
}

/// The time until the guard drops is workspace `id`'s (named `name`), split by phase.
#[inline]
pub fn span(id: i64, name: &str) -> Span {
    let observed = super::observe::observed();

    if observed {
        super::observe::stepping(id, name);
    }

    if !live() {
        return Span {
            timed: false,
            observed,
        };
    }

    OPEN.fetch_add(1, Ordering::Relaxed);
    ledger().open(id, name, current(), Instant::now());
    Span {
        timed: true,
        observed,
    }
}

/// When workspace steps ran, outermost span by span; one still open ends at `now`.
pub(super) fn span_intervals(now: Instant) -> Vec<(Instant, Instant)> {
    ledger()
        .spans
        .iter()
        .map(|&(start, end)| (start, end.unwrap_or(now)))
        .collect()
}

/// The time of every workspace stepped so far, in the order they were first stepped.
pub fn times() -> Vec<WorkspaceTime> {
    ledger().rows.iter().map(|(_, row)| row.clone()).collect()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn time_goes_to_the_open_workspace_by_phase() {
        let mut ledger = Ledger::new();
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);

        // The build program's own time before any span is nobody's.
        ledger.charge(Phase::Checking, at(0));
        ledger.charge(Phase::Checking, at(100));
        ledger.open(7, "app", Phase::Checking, at(100));
        ledger.charge(Phase::Parsing, at(130));
        ledger.charge(Phase::Checking, at(200));
        ledger.charge(Phase::Running, at(250));
        ledger.close(Phase::Checking, at(260));
        // Back in the build program: not charged.
        ledger.charge(Phase::Running, at(900));

        let (_, row) = &ledger.rows[0];

        assert_eq!(row.name, "app");
        assert!((row.parse - 0.03).abs() < 1e-9, "{row:?}");
        assert!((row.check - (0.07 + 0.01)).abs() < 1e-9, "{row:?}");
        assert!((row.run - 0.05).abs() < 1e-9, "{row:?}");
    }

    #[test]
    fn a_workspace_stepped_inside_another_takes_the_time_from_it() {
        let mut ledger = Ledger::new();
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);

        ledger.open(1, "outer", Phase::Checking, at(0));
        ledger.open(2, "inner", Phase::Checking, at(40));
        ledger.close(Phase::Checking, at(100));
        ledger.close(Phase::Checking, at(130));

        assert!((ledger.rows[0].1.total() - 0.07).abs() < 1e-9);
        assert!((ledger.rows[1].1.total() - 0.06).abs() < 1e-9);
    }

    #[test]
    fn stepping_a_workspace_again_adds_to_its_row() {
        let mut ledger = Ledger::new();
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);

        ledger.open(1, "app", Phase::Checking, at(0));
        ledger.close(Phase::Checking, at(10));
        ledger.open(1, "app", Phase::Checking, at(50));
        ledger.close(Phase::Checking, at(70));

        assert_eq!(ledger.rows.len(), 1);
        assert!((ledger.rows[0].1.total() - 0.03).abs() < 1e-9);
    }

    #[test]
    fn outermost_spans_are_kept_as_intervals() {
        let mut ledger = Ledger::new();
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);

        ledger.open(1, "outer", Phase::Checking, at(10));
        ledger.open(2, "inner", Phase::Checking, at(20));
        ledger.close(Phase::Checking, at(30));
        ledger.close(Phase::Checking, at(40));
        ledger.open(1, "outer", Phase::Checking, at(60));

        assert_eq!(ledger.spans, [(at(10), Some(at(40))), (at(60), None)]);
    }
}
