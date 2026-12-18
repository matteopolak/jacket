//! What a compile is doing, for a program that shows it elsewhere than on the terminal (the
//! language server's work-done progress).
//!
//! [`observe`] turns the counters on; they are the ones the terminal status reads, kept the same
//! way: relaxed atomics, one load per hook when nobody looks. Nothing in the compiler waits for
//! the reader, which samples [`snapshot`] at its own pace. A few facts are not counts (which
//! `#run` is executing, which workspace a build program is stepping); they live behind a lock
//! that is taken once per `#run` or workspace step, not per procedure.
//!
//! Compiles can run on several threads at once, so the phases are tallied by how many threads
//! are in each rather than kept as one value that guards put back.
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use super::{PHASES, Phase};

static OBSERVED: AtomicBool = AtomicBool::new(false);

/// How many threads are in each phase, by `Phase as usize`.
static ACTIVE: [AtomicU32; PHASES.len()] = [const { AtomicU32::new(0) }; PHASES.len()];
static QUEUED_PROCEDURES: AtomicU32 = AtomicU32::new(0);
static EXPECTED_FILES: AtomicU32 = AtomicU32::new(0);
static EXPECTED_PROCEDURES: AtomicU32 = AtomicU32::new(0);
/// The innermost phase entered last, which is what the thread most recently started is doing.
static LATEST: AtomicU32 = AtomicU32::new(Phase::Starting as u32);
static NEXT_RUN: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
struct Facts {
    /// The `#run`s executing, outermost first, by id.
    runs: Vec<(u64, String)>,
    /// The workspaces a build program stepped, in the order they were first stepped.
    workspaces: Vec<(i64, String)>,
    /// The work outside a compile's phases that has a name (`indexing the standard library`),
    /// by id.
    activities: Vec<(u64, &'static str)>,
    /// The workspaces being stepped now, innermost last.
    stepping: Vec<i64>,
}

static FACTS: Mutex<Facts> = Mutex::new(Facts {
    runs: Vec::new(),
    activities: Vec::new(),
    workspaces: Vec::new(),
    stepping: Vec::new(),
});

fn facts() -> std::sync::MutexGuard<'static, Facts> {
    FACTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Whether the counters are kept for an observer.
#[inline]
pub(super) fn observed() -> bool {
    OBSERVED.load(Ordering::Relaxed)
}

/// Starts or stops keeping the counters for [`snapshot`], and forgets what was counted. Only
/// one observer at a time makes sense: it is the process's.
pub fn observe(on: bool) {
    reset();
    OBSERVED.store(on, Ordering::Relaxed);
}

/// Forgets what was counted, for the next piece of work to be measured from zero.
pub fn reset() {
    super::FILES.store(0, Ordering::Relaxed);
    super::PROCEDURES.store(0, Ordering::Relaxed);
    QUEUED_PROCEDURES.store(0, Ordering::Relaxed);
    EXPECTED_FILES.store(0, Ordering::Relaxed);
    EXPECTED_PROCEDURES.store(0, Ordering::Relaxed);

    let mut facts = facts();

    facts.workspaces.clear();
}

/// How many files the compiles under way are expected to read, when that is known beforehand
/// (from a scan of what the program loads): the observer shows files read out of these. `0`
/// when unknown.
pub fn expect_files(count: u32) {
    EXPECTED_FILES.store(count, Ordering::Relaxed);
}

/// How many bodies the compile about to start is expected to check, when an earlier compile of
/// the same program said: the observer shows bodies checked out of these, not out of those
/// queued so far. `0` when unknown.
pub fn expect_procedures(count: u32) {
    EXPECTED_PROCEDURES.store(count, Ordering::Relaxed);
}

/// A procedure body was queued to be checked.
#[inline]
pub fn procedure_queued() {
    if super::counting() {
        QUEUED_PROCEDURES.fetch_add(1, Ordering::Relaxed);
    }
}

/// Called by [`super::enter`] and its guard.
/// Returns what the innermost phase was, for `left` to put back.
#[inline]
pub(super) fn entered(phase: Phase) -> u32 {
    ACTIVE[phase as usize].fetch_add(1, Ordering::Relaxed);
    LATEST.swap(phase as u32, Ordering::Relaxed)
}

/// Puts `previous` back as the innermost phase, unless threads that left in another order than
/// they entered have made it stale: with none in any phase it is `Starting`.
#[inline]
pub(super) fn left(phase: Phase, previous: u32) {
    ACTIVE[phase as usize].fetch_sub(1, Ordering::Relaxed);

    let idle = ACTIVE.iter().all(|n| n.load(Ordering::Relaxed) == 0);

    LATEST.store(
        if idle {
            Phase::Starting as u32
        } else {
            previous
        },
        Ordering::Relaxed,
    );
}

/// Ends its `#run` when dropped.
#[must_use]
pub struct RunGuard(Option<u64>);

impl Drop for RunGuard {
    fn drop(&mut self) {
        if let Some(id) = self.0 {
            facts().runs.retain(|(run, _)| *run != id);
        }
    }
}

/// Compile-time code starts running until the guard drops. `label` says which, as the observer
/// shows it (`#run build (first.jai:18)`); it is only made when somebody observes.
#[inline]
pub fn run_started(label: impl FnOnce() -> String) -> RunGuard {
    if !observed() {
        return RunGuard(None);
    }

    let id = NEXT_RUN.fetch_add(1, Ordering::Relaxed);

    facts().runs.push((id, label()));
    RunGuard(Some(id))
}

/// Ends its activity when dropped.
#[must_use]
pub struct ActivityGuard(Option<u64>);

impl Drop for ActivityGuard {
    fn drop(&mut self) {
        if let Some(id) = self.0 {
            facts().activities.retain(|(activity, _)| *activity != id);
        }
    }
}

/// Work that is not a phase of a compile, which an observer is told by name as long as the
/// guard lives: `work("indexing the standard library")`.
#[inline]
pub fn work(label: &'static str) -> ActivityGuard {
    if !observed() {
        return ActivityGuard(None);
    }

    let id = NEXT_RUN.fetch_add(1, Ordering::Relaxed);

    facts().activities.push((id, label));
    ActivityGuard(Some(id))
}

/// Called by `workspace_span` while it is open.
pub(super) fn stepping(id: i64, name: &str) {
    let mut facts = facts();

    if !facts.workspaces.iter().any(|(known, _)| *known == id) {
        facts.workspaces.push((id, name.to_string()));
    }

    facts.stepping.push(id);
}

pub(super) fn stepped() {
    facts().stepping.pop();
}

/// The workspace a build program is stepping.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stepping {
    /// By the order the build program first stepped them, from 1.
    pub number: u32,
    pub name: String,
}

/// What the compiler is doing now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Observation {
    /// The innermost thing under way: what the thread that last entered a phase is doing.
    pub phase: Phase,
    /// Threads in each of the phases that are measured against a total.
    pub parsing: bool,
    pub checking: bool,
    /// Compile-time code is running.
    pub running: bool,
    pub files: u32,
    /// Files expected to be read, `0` when not known beforehand.
    pub files_expected: u32,
    pub procedures: u32,
    /// Bodies queued so far; it grows as the program is discovered.
    pub procedures_queued: u32,
    /// Bodies expected to be checked, `0` when not known beforehand.
    pub procedures_expected: u32,
    /// The outermost `#run` executing.
    pub run: Option<String>,
    /// The latest work under way that is not a phase of a compile.
    pub activity: Option<&'static str>,
    /// The workspace a build program is stepping, and how many it has stepped.
    pub workspace: Option<Stepping>,
    pub workspaces: u32,
}

/// What [`observe`] has counted, and what is under way.
pub fn snapshot() -> Observation {
    let active = |phase: Phase| ACTIVE[phase as usize].load(Ordering::Relaxed) > 0;
    let phase = PHASES
        .get(LATEST.load(Ordering::Relaxed) as usize)
        .copied()
        .unwrap_or(Phase::Starting);
    let facts = facts();
    let workspace = facts.stepping.last().and_then(|id| {
        let at = facts.workspaces.iter().position(|(known, _)| known == id)?;

        Some(Stepping {
            number: u32::try_from(at + 1).unwrap_or(u32::MAX),
            name: facts.workspaces[at].1.clone(),
        })
    });

    Observation {
        phase,
        parsing: active(Phase::Parsing),
        checking: active(Phase::Checking),
        running: active(Phase::Running),
        files: super::FILES.load(Ordering::Relaxed),
        files_expected: EXPECTED_FILES.load(Ordering::Relaxed),
        procedures: super::PROCEDURES.load(Ordering::Relaxed),
        procedures_queued: QUEUED_PROCEDURES.load(Ordering::Relaxed),
        procedures_expected: EXPECTED_PROCEDURES.load(Ordering::Relaxed),
        run: facts.runs.first().map(|(_, label)| label.clone()),
        activity: facts.activities.last().map(|(_, label)| *label),
        workspace,
        workspaces: u32::try_from(facts.workspaces.len()).unwrap_or(u32::MAX),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phases_are_tallied_by_thread_and_idle_when_all_have_left() {
        let outer = entered(Phase::Parsing);
        let inner = entered(Phase::Checking);

        left(Phase::Parsing, outer);
        assert!(ACTIVE[Phase::Checking as usize].load(Ordering::Relaxed) > 0);
        left(Phase::Checking, inner);
        assert_eq!(LATEST.load(Ordering::Relaxed), Phase::Starting as u32);
    }
}
