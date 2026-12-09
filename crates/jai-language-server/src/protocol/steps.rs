//! How long the steps of the editor's loop take (`jai/stats`): each message, and each piece of
//! work the transport runs between messages. The loop has to stay quick, so the benchmarks gate
//! on the slowest step, by name.
use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::{Value, json};

use super::JsonSession;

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
    pub fn timed<T>(&mut self, name: &str, f: impl FnOnce(&mut Self) -> T) -> T {
        let started = jaic::platform::Stopwatch::start();
        let out = f(self);

        self.steps.record(name, started.elapsed());
        out
    }

    /// Log each step of the loop that takes longer than `budget` (none: log nothing).
    pub fn log_slow_steps(&mut self, budget: Option<Duration>) {
        self.steps.budget = budget;
    }
}
