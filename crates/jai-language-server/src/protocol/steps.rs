//! How long the steps of the editor's loop take (`jai/stats`): each message, and each piece of
//! work the transport runs between messages. The loop has to stay quick, so the benchmarks gate
//! on the slowest step, by name.
use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::{Value, json};

use super::JsonSession;

/// The step the loop is in, for the wait of input that arrives meanwhile.
static CURRENT: std::sync::Mutex<&'static str> = std::sync::Mutex::new("idle");

/// The name of the step the loop is in (`"idle"` between steps).
pub fn current_step() -> &'static str {
    CURRENT.lock().map_or("idle", |name| *name)
}

thread_local! {
    /// The parts a request spent its time in (`phase`), kept for the request's record.
    static PHASES: std::cell::RefCell<Vec<(&'static str, Duration)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Runs `f` as the part `name` of the request being answered: `jai/stats` lists it beside the
/// request's own time, as `request / name`.
pub(crate) fn phase<T>(name: &'static str, f: impl FnOnce() -> T) -> T {
    let started = jaic::platform::Stopwatch::start();
    let out = f();

    PHASES.with(|phases| phases.borrow_mut().push((name, started.elapsed())));
    out
}

pub(super) fn enter_step(name: &'static str) {
    if let Ok(mut current) = CURRENT.lock() {
        *current = name;
    }
}

#[derive(Default)]
pub(super) struct Steps {
    by_name: BTreeMap<String, Step>,
    /// A step longer than this is logged when it ends (debug builds of the server).
    budget: Option<Duration>,
}

#[derive(Default)]
struct Step {
    count: u64,
    total: Duration,
    max: Duration,
}

impl Steps {
    pub(super) fn record(&mut self, name: &str, took: Duration) {
        if let Some(budget) = self.budget
            && took > budget
        {
            eprintln!(
                "jailsp: `{name}` took {:.1} ms on the editor's loop",
                took.as_secs_f64() * 1e3
            );
        }

        let step = match self.by_name.get_mut(name) {
            Some(step) => step,
            None => self.by_name.entry(name.to_owned()).or_default(),
        };

        step.count += 1;
        step.total += took;
        step.max = step.max.max(took);
    }

    /// `{name: {count, totalMs, maxMs}}`.
    pub(super) fn json(&self) -> Value {
        let ms = |d: Duration| d.as_secs_f64() * 1e3;

        self.by_name
            .iter()
            .map(|(name, s)| {
                (
                    name.clone(),
                    json!({"count": s.count, "totalMs": ms(s.total), "maxMs": ms(s.max)}),
                )
            })
            .collect::<serde_json::Map<_, _>>()
            .into()
    }
}

impl JsonSession {
    /// Runs `f` as the step `name` of the transport's loop, timed for `jai/stats`.
    pub fn timed<T>(&mut self, name: &'static str, f: impl FnOnce(&mut Self) -> T) -> T {
        let started = jaic::platform::Stopwatch::start();

        enter_step(name);

        let out = f(self);

        enter_step("idle");

        self.steps.record(name, started.elapsed());
        self.record_phases(name);
        out
    }

    /// Add the parts the request `step` spent its time in to its record.
    pub(super) fn record_phases(&mut self, step: &str) {
        for (name, took) in PHASES.with(|phases| std::mem::take(&mut *phases.borrow_mut())) {
            self.steps.record(&format!("{step} / {name}"), took);
        }
    }

    /// Input waited this long, since it arrived, for the step the loop was in (`jai/stats` lists
    /// it by that step: the time an editor's request waits before the loop starts it).
    pub fn note_wait(&mut self, during: &str, waited: Duration) {
        self.steps
            .record(&format!("input waited during {during}"), waited);
    }

    /// Log each step of the loop that takes longer than `budget` (none: log nothing).
    pub fn log_slow_steps(&mut self, budget: Option<Duration>) {
        self.steps.budget = budget;
    }
}
