//! Standard work-done progress for native indexing, created before any work begins.
use std::time::{Duration, Instant};

use jaic::progress::{Observation, Phase, grouped};
use serde_json::{Value, json};

use super::{JsonSession, ProtocolError};

/// How long background work runs before a client is shown any progress for it. A reindex after
/// an edit usually ends well inside this, and sends no progress at all.
pub(super) const PROGRESS_DELAY: Duration = Duration::from_millis(500);

pub(super) struct IndexProgress {
    delay: Duration,
    /// When the work now under way began; `None` when idle.
    since: Option<Instant>,
    pub supported: bool,
    pub initialized: bool,
    sequence: u64,
    waiting: Option<String>,
    ready: bool,
    active: bool,
    message: String,
    /// The highest percentage shown; `0` until the work can be measured.
    percentage: u32,
    /// The percentage the last report carried, `None` when it carried none.
    shown: Option<u32>,
    finished: usize,
    total: usize,
    /// What the compiler had counted when the last program was finished: the current program is
    /// measured from there.
    base: Base,
    /// When a report was last sent, for `REPORT_INTERVAL`.
    sent: Option<Instant>,
}

/// How often a report may follow another: ten a second.
const REPORT_INTERVAL: Duration = Duration::from_millis(100);


/// The compiler's counters at a point of the run.
#[derive(Clone, Copy, Default)]
struct Base {
    files: u32,
    procedures: u32,
    queued: u32,
}

impl Base {
    fn of(seen: &Observation) -> Self {
        Self {
            files: seen.files,
            procedures: seen.procedures,
            queued: seen.procedures_queued,
        }
    }
}

/// What a progress report says: how far along the work is, when that can be told, and what the
/// compiler is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Report {
    /// Left out when the work cannot be measured (compile-time code is running), rather than
    /// parked at the last number or at 0%.
    pub percentage: Option<u32>,
    pub message: String,
}

/// The share of a program's check that reading its files is: the rest is checking bodies.
const PARSE_SHARE: f64 = 0.2;

/// The share of the whole run that compiling the programs is: the rest is their lints and
/// diagnostics, which come after.
const COMPILE_SHARE: f64 = 0.8;

/// How far through the program being compiled the compiler is, from `0.0` to just short of
/// `1.0`: files read out of the files its loads reach, and bodies checked out of the bodies
/// queued so far, weighted by how long each takes. `None` when nothing is known yet, or during
/// compile-time code, whose length nothing says.
fn inside_program(seen: &Observation, base: Base) -> Option<f64> {
    if seen.phase == Phase::Running {
        return None;
    }

    let files = seen.files.saturating_sub(base.files);
    let checked = seen.procedures.saturating_sub(base.procedures);
    let queued = seen.procedures_queued.saturating_sub(base.queued);

    if files == 0 && queued == 0 {
        return None;
    }

    let read = if seen.files_expected > 0 {
        f64::from(files) / f64::from(seen.files_expected.max(files))
    } else {
        f64::from(u8::from(queued > 0))
    };

    // With no earlier check of the program to say how many bodies it has, those found so far
    // are all there is, and checking them as they are found says nothing about what is left:
    // the bar waits for the count rather than sitting near the end.
    if seen.procedures_expected == 0 {
        return (read < 1.0).then_some(PARSE_SHARE * read);
    }

    let checking = f64::from(checked.min(queued.max(seen.procedures_expected)))
        / f64::from(queued.max(seen.procedures_expected));

    Some((PARSE_SHARE * read + (1.0 - PARSE_SHARE) * checking).min(0.99))
}

/// What the compiler is doing, as a person reads it: `parsing 212/480 files`,
/// `checking 3,410/9,800 procedures`, `running #run build (first.jai:18)`, led by the
/// workspace a build program is stepping.
fn describe(seen: &Observation, diagnostics: bool) -> String {
    let step = match seen.phase {
        Phase::Parsing => Some(if seen.files_expected > 0 {
            format!(
                "parsing {}/{} files",
                grouped(seen.files),
                grouped(seen.files_expected.max(seen.files))
            )
        } else {
            format!("parsing {} files", grouped(seen.files))
        }),
        Phase::Checking => Some(format!(
            "checking {}/{} procedures",
            grouped(seen.procedures),
            grouped(seen.procedures_queued.max(seen.procedures))
        )),
        _ => seen.run.as_ref().map(|run| format!("running {run}")),
    };

    match (&seen.workspace, step) {
        (Some(workspace), Some(step)) => format!(
            "compiling workspace {} ({}, from build): {step}",
            workspace.number, workspace.name
        ),
        (Some(workspace), None) => format!(
            "compiling workspace {} ({}, from build)",
            workspace.number, workspace.name
        ),
        (None, Some(step)) => step,
        (None, None) => seen
            .activity
            .unwrap_or(if diagnostics {
                "collecting diagnostics"
            } else {
                "indexing"
            })
            .into(),
    }
}

/// `value` with a percentage when the work can be measured; otherwise the bar is left
/// indeterminate rather than parked at a number.
fn with_percentage(mut value: Value, percentage: Option<u32>) -> Value {
    if let Some(percentage) = percentage {
        value["percentage"] = json!(percentage);
    }

    value
}

impl Default for IndexProgress {
    fn default() -> Self {
        Self {
            delay: PROGRESS_DELAY,
            since: None,
            supported: false,
            initialized: false,
            sequence: 0,
            waiting: None,
            ready: false,
            active: false,
            message: String::new(),
            percentage: 0,
            shown: None,
            finished: 0,
            total: 0,
            base: Base::default(),
            sent: None,
        }
    }
}

impl IndexProgress {
    pub(super) fn set_delay(&mut self, delay: Duration) {
        self.delay = delay;
    }

    /// Whether the work has run past the delay. Idle (`working` false) forgets when it began, so
    /// the next piece of work starts the clock again.
    pub(super) fn due(&mut self, working: bool, cold: bool) -> bool {
        if !working {
            self.since = None;

            return false;
        }

        // The first index of a workspace has no history to be quick by: it is shown sooner.
        let delay = if cold {
            self.delay / 10
        } else {
            self.delay
        };

        self.since.get_or_insert_with(Instant::now).elapsed() >= delay
    }

    /// The `jai/programs` progress during indexing: `{ finished, total, percentage?, message }`,
    /// left out until the first entry is counted. `finished`, `total` and `percentage` only move
    /// forward within one run; `percentage` is left out when compile-time code runs.
    pub(super) fn status(&mut self, counts: (usize, usize), diagnostics: bool) -> Option<Value> {
        let report = self.advance(counts, diagnostics, &jaic::progress::snapshot());
        let mut value =
            json!({"finished": self.finished, "total": self.total, "message": report.message});

        if let Some(percentage) = report.percentage {
            value["percentage"] = json!(percentage);
        }

        (self.total > 0).then_some(value)
    }

    /// The report for the entries `(finished, total)` and what the compiler is doing. The
    /// percentage and the finished count only move forward within one begin/end, even when a
    /// build metaprogram grows the total.
    fn advance(
        &mut self,
        (finished, total): (usize, usize),
        diagnostics: bool,
        seen: &Observation,
    ) -> Report {
        let message = describe(seen, diagnostics);

        if total == 0 {
            return Report {
                percentage: None,
                message,
            };
        }

        if diagnostics {
            // The programs are compiled; their lints and diagnostics are the last of the run.
            let done = finished.min(total) as f64 / total as f64;
            let measured = ((COMPILE_SHARE + (1.0 - COMPILE_SHARE) * done) * 100.0) as u32;

            self.percentage = self.percentage.max(measured.min(100));

            return Report {
                percentage: Some(self.percentage),
                message: format!("{message} (program {}/{total})", (finished + 1).min(total)),
            };
        }

        if finished > self.finished {
            self.base = Base::of(seen);
        }

        self.finished = self.finished.max(finished);
        let total = total.max(self.finished);

        self.total = total;

        let message = if total > 1 {
            format!(
                "{message} (program {}/{total})",
                (self.finished + 1).min(total)
            )
        } else {
            message
        };
        let fraction = match inside_program(seen, self.base) {
            Some(inside) => Some(COMPILE_SHARE * (self.finished as f64 + inside) / total as f64),
            None if self.finished > 0 => Some(COMPILE_SHARE * self.finished as f64 / total as f64),
            None => None,
        };
        let measured = fraction.map(|f| ((f * 100.0) as u32).min(100));

        if let Some(measured) = measured {
            self.percentage = self.percentage.max(measured);
        }

        Report {
            // Nothing measured yet is no number, not 0%.
            percentage: (measured.is_some() && self.percentage > 0).then_some(self.percentage),
            message,
        }
    }

    pub(super) fn restart(&mut self) {
        self.percentage = 0;
        self.shown = None;
        self.finished = 0;
        self.total = 0;
        self.base = Base::default();
    }
}

impl JsonSession {
    /// Show progress only for work that runs this long, instead of the default half second.
    pub fn set_progress_delay(&mut self, delay: Duration) {
        self.index_progress.set_delay(delay);
        self.status_progress.set_delay(delay);
    }

    /// Start or finish the native transport's indexing indicator. Nothing begins until the work
    /// has run for `PROGRESS_DELAY`; an end is sent whenever a begin was. `true` asks the transport
    /// to serve input until the client acknowledges creation of the progress token.
    pub fn indexing_progress(&mut self) -> Result<(bool, Vec<String>), ProtocolError> {
        // The one meaning of "done": the end goes out when `indexing_finished` turns true. The
        // counts only give the percentage.
        let working = !self.session.indexing_finished();

        if !self.index_progress.supported || !self.index_progress.initialized {
            return Ok((false, Vec::new()));
        }

        let due = self
            .index_progress
            .due(working, working && self.session.index_is_cold());

        if !working && !self.index_progress.active {
            return Ok((false, Vec::new()));
        }

        let (finished, total) = self.session.indexing_counts();
        let diagnostics = self.session.indexing_diagnostics();
        let state = &mut self.index_progress;
        let Report {
            percentage,
            message,
        } = state.advance((finished, total), diagnostics, &jaic::progress::snapshot());
        let token = format!("jai-index-{}", state.sequence);
        let messages = if !working {
            if !state.active {
                return Ok((false, Vec::new()));
            }

            state.active = false;
            state.ready = false;
            state.restart();
            self.session.reset_indexing_counts();
            vec![json!({"jsonrpc":"2.0","method":"$/progress","params":{
                "token":token,"value":{"kind":"end"}}})]
        } else if !due && !state.active {
            return Ok((state.waiting.is_some(), Vec::new()));
        } else if state.waiting.is_some() {
            return Ok((true, Vec::new()));
        } else if state.ready {
            if state.active {
                if state.message == message && state.shown == percentage {
                    return Ok((false, Vec::new()));
                }

                // At most ten a second: the next tick sends what is newest.
                if state.sent.is_some_and(|at| at.elapsed() < REPORT_INTERVAL) {
                    return Ok((false, Vec::new()));
                }

                state.message.clone_from(&message);
                state.shown = percentage;
                state.sent = Some(Instant::now());
                vec![json!({"jsonrpc":"2.0","method":"$/progress","params":{
                    "token":token,"value":with_percentage(json!({"kind":"report","message":message}), percentage)}})]
            } else {
                state.active = true;
                state.message.clone_from(&message);
                state.shown = percentage;
                state.sent = Some(Instant::now());
                vec![json!({"jsonrpc":"2.0","method":"$/progress","params":{
                    "token":token,"value":with_percentage(json!({"kind":"begin","title":"jacket","message":message,"cancellable":false}), percentage)}})]
            }
        } else {
            state.sequence += 1;
            let token = format!("jai-index-{}", state.sequence);
            let id = format!("jai-index-create-{}", state.sequence);

            state.waiting = Some(id.clone());
            vec![
                json!({"jsonrpc":"2.0","id":id,"method":"window/workDoneProgress/create","params":{"token":token}}),
            ]
        };

        Ok((state.waiting.is_some(), self.encode_unprompted(messages)?))
    }

    /// How long a transport that waits for compiles on other threads may sleep when `working`:
    /// as long as a report may be sent, when a client is shown the indexing as it goes
    /// (work-done progress, or `jai/programs` with its `progress`); `None` otherwise.
    pub fn progress_wait(&self, working: bool) -> Option<Duration> {
        let shown = (self.index_progress.supported && self.index_progress.initialized)
            || self.program_status.is_some();

        (working && shown).then_some(REPORT_INTERVAL)
    }

    pub(super) fn progress_reply(&mut self, input: &str) {
        if self.index_progress.waiting.is_none() {
            return;
        }

        let Ok(value) = serde_json::from_str::<Value>(input) else {
            return;
        };

        if value.get("method").is_some()
            || value["id"].as_str() != self.index_progress.waiting.as_deref()
        {
            return;
        }

        self.index_progress.waiting = None;

        if value.get("error").is_some() {
            self.index_progress.supported = false;
        } else {
            self.index_progress.ready = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use jaic::progress::{Observation, Phase};

    use super::{IndexProgress, describe};

    fn checking(files: u32, procedures: u32, queued: u32) -> Observation {
        Observation {
            phase: Phase::Checking,
            parsing: false,
            checking: true,
            running: false,
            files,
            files_expected: 10,
            procedures,
            procedures_queued: queued,
            procedures_expected: 0,
            run: None,
            activity: None,
            workspace: None,
            workspaces: 0,
        }
    }

    fn running(run: &str) -> Observation {
        Observation {
            phase: Phase::Running,
            checking: false,
            running: true,
            run: Some(run.into()),
            ..checking(0, 0, 0)
        }
    }

    fn percentage(
        progress: &mut IndexProgress,
        counts: (usize, usize),
        seen: &Observation,
    ) -> Option<u32> {
        progress.advance(counts, false, seen).percentage
    }

    #[test]
    fn a_growing_total_does_not_move_the_bar_back() {
        let mut progress = IndexProgress::default();
        let none = running("#run x (a.jai:1)");

        assert_eq!(percentage(&mut progress, (0, 0), &none), None);
        // Compiling the programs is four fifths of the run.
        assert_eq!(percentage(&mut progress, (2, 4), &none), Some(40));
        // A build metaprogram added entries: the bar holds, the counter keeps its meaning.
        assert_eq!(percentage(&mut progress, (3, 12), &none), Some(40));
        // A restarted phase reports fewer finished entries than before.
        assert_eq!(percentage(&mut progress, (1, 12), &none), Some(40));
        assert_eq!(percentage(&mut progress, (12, 12), &none), Some(80));
        progress.restart();
        assert_eq!(percentage(&mut progress, (1, 5), &none), Some(16));
    }

    #[test]
    fn a_program_ruled_out_moves_the_bar_forward() {
        let mut progress = IndexProgress::default();
        let none = running("#run x (a.jai:1)");

        assert_eq!(percentage(&mut progress, (1, 2), &none), Some(40));
        // The other candidate turned out to be part of the first program.
        assert_eq!(percentage(&mut progress, (1, 1), &none), Some(80));
    }

    #[test]
    fn a_program_is_measured_by_files_and_bodies() {
        let mut progress = IndexProgress::default();
        let expecting = |files, checked, queued| Observation {
            procedures_expected: 100,
            ..checking(files, checked, queued)
        };

        // Nothing counted yet: no number rather than 0%.
        assert_eq!(percentage(&mut progress, (0, 1), &expecting(0, 0, 0)), None);
        // All ten files read, none of 100 bodies checked: the files are a fifth of a program.
        assert_eq!(
            percentage(&mut progress, (0, 1), &expecting(10, 0, 100)),
            Some(16)
        );
        assert_eq!(
            percentage(&mut progress, (0, 1), &expecting(10, 50, 100)),
            Some(48)
        );
        // More bodies are found than were expected: the share drops, the bar does not.
        assert_eq!(
            percentage(&mut progress, (0, 1), &expecting(10, 50, 200)),
            Some(48)
        );
    }

    #[test]
    fn a_first_check_shows_no_number_once_its_files_are_read() {
        let mut progress = IndexProgress::default();
        let reading = Observation {
            files_expected: 100,
            ..checking(50, 3, 3)
        };

        // Files still being read are measured; the bodies, with no count to compare them with,
        // are not.
        assert_eq!(percentage(&mut progress, (0, 1), &reading), Some(8));
        assert_eq!(
            percentage(&mut progress, (0, 1), &checking(100, 300, 400)),
            None
        );
    }

    #[test]
    fn the_bodies_an_earlier_check_made_say_how_many_to_expect() {
        let mut progress = IndexProgress::default();
        let mut seen = checking(10, 0, 10);

        seen.procedures_expected = 1000;
        // Ten bodies are queued so far, but a thousand are expected: ten checked is not the end.
        seen.procedures = 10;
        assert_eq!(percentage(&mut progress, (0, 1), &seen), Some(16));
        seen.procedures = 500;
        seen.procedures_queued = 800;
        assert_eq!(percentage(&mut progress, (0, 1), &seen), Some(48));
    }

    #[test]
    fn lints_and_diagnostics_are_the_last_fifth() {
        let mut progress = IndexProgress::default();
        let mut seen = checking(0, 0, 0);

        seen.phase = Phase::Starting;
        seen.checking = false;
        seen.activity = Some("checking lints");
        let report = progress.advance((0, 2), true, &seen);

        assert_eq!(report.percentage, Some(80));
        assert_eq!(report.message, "checking lints (program 1/2)");
        assert_eq!(progress.advance((1, 2), true, &seen).percentage, Some(90));
        assert_eq!(progress.advance((2, 2), true, &seen).percentage, Some(100));
    }

    #[test]
    fn compile_time_code_leaves_the_number_out_and_names_the_run() {
        let mut progress = IndexProgress::default();

        progress.advance((0, 1), false, &checking(10, 50, 100));
        let report = progress.advance((0, 1), false, &running("#run build() (first.jai:18)"));

        assert_eq!(report.percentage, None);
        assert_eq!(report.message, "running #run build() (first.jai:18)");
    }

    #[test]
    fn messages_say_what_is_happening() {
        assert_eq!(
            describe(&checking(10, 3410, 9800), false),
            "checking 3,410/9,800 procedures"
        );

        let workspace = Observation {
            workspace: Some(jaic::progress::Stepping {
                number: 2,
                name: "focus".into(),
            }),
            ..checking(10, 1, 2)
        };

        assert_eq!(
            describe(&workspace, false),
            "compiling workspace 2 (focus, from build): checking 1/2 procedures"
        );
    }
}
