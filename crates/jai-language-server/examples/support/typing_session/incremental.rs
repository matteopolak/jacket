//! Incremental equals fresh: a server that was edited must answer like one opened on the final
//! text.
//!
//! A [`Fuzz`] opens the documents, asks every question once (the caches an edit would patch), then
//! runs scenarios from `incremental_scenarios.rs` (edit and undo, quick fixes, whole-declaration
//! paste and cut, a comment or string opened mid-file, typing through a body, several ranges in
//! one change, whole-file replacement, token splices, `jacket.toml` changes). After each state a
//! scenario names it compares what the edited server answers with what a fresh server answers on
//! the same texts: diagnostics, semantic tokens, hover and definition at sampled positions,
//! document symbols and inlay hints, for every open document. An exact undo returns to the
//! original text, so it must return to the original answers.
//!
//! A failure carries the edit script, shortened by delta debugging to the edits that still make the
//! two servers differ. [`Action::to_rust`] writes a script as code for a regression test, and
//! [`replay`] runs it again.

use super::{
    Choices, Clock, Config, DocumentUri, Input, Position, Query, Range, Session, Snapshot,
    TextChange, answer, any_omits_literal, byte_of, omits_literal, open_session, pos_of, sanity,
    snapshot_difference, sorted_debug, stale_damage,
};

#[path = "incremental_scenarios.rs"]
mod scenarios;

pub(crate) use scenarios::undo_cycles;

/// One replacement inside a document, in the coordinates of the text before it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Edit {
    pub start: Position,
    pub end: Position,
    pub text: String,
}

/// What the editor sends in one notification.
#[derive(Clone, Debug)]
pub(crate) enum Op {
    /// `didChange` with these incremental changes, each against the text the earlier ones left.
    Change {
        doc: usize,
        edits: Vec<Edit>,
    },
    /// `didChange` with the whole new text.
    Replace {
        doc: usize,
        text: String,
    },
    /// `didChange` of the first configuration document (`jacket.toml`) with its whole new text, then
    /// `didSave` (settings apply when the file is saved).
    Settings {
        text: String,
    },
    /// Every question of a comparison, asked of the edited server (which keeps the answers it
    /// cached).
    Observe,
}

/// An [`Op`] and what it was for, as the failure report lists it.
#[derive(Clone, Debug)]
pub(crate) struct Action {
    pub label: String,
    pub op: Op,
}

fn escape(text: &str) -> String {
    format!("{text:?}")
}

impl Edit {
    /// The edit as a call of the `edit` helper in regression tests.
    fn to_rust(&self) -> String {
        format!(
            "edit(({}, {}), ({}, {}), {})",
            self.start.line,
            self.start.character,
            self.end.line,
            self.end.character,
            escape(&self.text)
        )
    }
}

impl Action {
    /// The action as the text of a `Step` in a regression test.
    pub(crate) fn to_rust(&self) -> String {
        match &self.op {
            Op::Change {
                doc,
                edits,
            } => format!(
                "Op::Change {{ doc: {doc}, edits: vec![{}] }}, // {}",
                edits
                    .iter()
                    .map(Edit::to_rust)
                    .collect::<Vec<_>>()
                    .join(", "),
                self.label
            ),
            Op::Replace {
                doc,
                text,
            } => format!(
                "Op::Replace {{ doc: {doc}, text: {}.into() }}, // {}",
                escape(text),
                self.label
            ),
            Op::Settings {
                text,
            } => format!(
                "Op::Settings {{ text: {}.into() }}, // {}",
                escape(text),
                self.label
            ),
            Op::Observe => format!("Op::Observe, // {}", self.label),
        }
    }
}

/// A difference the checker found, with the script that led to it.
#[derive(Debug)]
pub(crate) struct Failure {
    /// The state that differed (`after undo of ...`) and the first difference.
    pub message: String,
    /// The edits sent until then.
    pub script: Vec<Action>,
    /// The shortest sub-script that still differs from a fresh server, as code.
    pub minimised: Option<Vec<Action>>,
}

impl Failure {
    /// The failure for a report: the first difference, then the shortest script as code.
    pub(crate) fn describe(&self) -> String {
        let mut out = self.message.clone();
        let shown = self.minimised.as_ref().unwrap_or(&self.script);

        out.push_str(&format!(
            "\n{} edits{}:",
            shown.len(),
            if self.minimised.is_some() {
                " (minimised)"
            } else {
                " (could not be minimised)"
            }
        ));

        for action in shown {
            out.push_str("\n    ");
            out.push_str(&action.to_rust());
        }

        out
    }
}

#[derive(Default, Debug)]
pub(crate) struct IncReport {
    /// Comparisons with a fresh server.
    pub checks: usize,
    /// Edits sent.
    pub edits: usize,
    /// Top-level declarations the server replaced in a kept compile.
    pub declarations: usize,
    /// Edits that checked a kept program again instead, by the reason the server gives.
    pub fallbacks: jai_language_server::DeclarationFallbacks,
    pub failures: Vec<Failure>,
}

/// The answers for one document besides what [`Snapshot`] holds.
struct Extra {
    symbols: Result<Vec<String>, String>,
    inlay: Result<Vec<String>, String>,
}

struct Observed {
    snapshot: Snapshot,
    extra: Extra,
}

/// The server under test and the checker's copy of everything it was sent.
pub(super) struct World<'a> {
    pub(super) input: &'a Input<'a>,
    pub(super) session: Session,
    pub(super) uris: Vec<DocumentUri>,
    pub(super) texts: Vec<String>,
    versions: Vec<i32>,
    /// The configuration documents' current texts (`jacket.toml` first).
    pub(super) setup: Vec<String>,
    setup_versions: Vec<i32>,
    probes: usize,
}

fn change_of(edit: &Edit) -> TextChange {
    TextChange {
        range: Some(Range {
            start: edit.start,
            end: edit.end,
        }),
        range_length: None,
        text: edit.text.clone(),
    }
}

/// Applies `edit` to `text`; the edit that undoes it. `None` when a position is not in the text.
fn apply_edit(text: &mut String, edit: &Edit) -> Option<Edit> {
    let start = byte_of(text, edit.start)?;
    let end = byte_of(text, edit.end)?;

    if start > end {
        return None;
    }

    let old = text[start..end].to_string();

    text.replace_range(start..end, &edit.text);

    Some(Edit {
        start: edit.start,
        end: pos_of(text, start + edit.text.len()),
        text: old,
    })
}

impl<'a> World<'a> {
    pub(super) fn new(input: &'a Input<'a>, probes: usize) -> Result<Self, String> {
        let texts: Vec<String> = input.docs.iter().map(|(_, t)| t.clone()).collect();

        Ok(Self {
            input,
            session: open_session(input, &texts)?,
            uris: input.docs.iter().map(|(u, _)| u.clone()).collect(),
            versions: vec![1; texts.len()],
            texts,
            setup: input.setup.iter().map(|(_, t)| t.clone()).collect(),
            setup_versions: vec![1; input.setup.len()],
            probes,
        })
    }

    /// Sends `op`; the op that undoes it. An error when the server refuses it or its text then
    /// differs from the checker's copy.
    pub(super) fn apply(&mut self, op: &Op) -> Result<Op, String> {
        match op {
            Op::Observe => Ok(Op::Observe),
            Op::Change {
                doc,
                edits,
            } => {
                let (doc, mut copy) = (*doc, self.texts[*doc].clone());
                let mut undo = Vec::new();
                let mut exact = true;

                for edit in edits {
                    match apply_edit(&mut copy, edit) {
                        Some(inverse) => undo.push(inverse),
                        None => exact = false,
                    }
                }

                let changes: Vec<TextChange> = edits.iter().map(change_of).collect();
                let before = self.texts[doc].clone();

                self.send(doc, &changes)?;

                if exact {
                    if self.texts[doc] != copy {
                        return Err(format!(
                            "the server holds {:?} after the edits, not {copy:?}",
                            self.texts[doc]
                        ));
                    }

                    undo.reverse();

                    return Ok(Op::Change {
                        doc,
                        edits: undo,
                    });
                }

                // A position outside the text: the server clamps it, and its text is the truth.
                Ok(Op::Replace {
                    doc,
                    text: before,
                })
            }
            Op::Replace {
                doc,
                text,
            } => {
                let before = self.texts[*doc].clone();
                let change = TextChange {
                    range: None,
                    range_length: None,
                    text: text.clone(),
                };

                self.send(*doc, &[change])?;
                Ok(Op::Replace {
                    doc: *doc,
                    text: before,
                })
            }
            Op::Settings {
                text,
            } => {
                let Some(uri) = self.input.setup.first().map(|(u, _)| u.clone()) else {
                    return Err("no configuration document".into());
                };
                let before = self.setup[0].clone();
                let change = TextChange {
                    range: None,
                    range_length: None,
                    text: text.clone(),
                };

                self.setup_versions[0] += 1;
                self.session
                    .change(&uri, self.setup_versions[0], &[change])
                    .map_err(|e| format!("{e:?}"))?;
                // Settings take effect when the file is saved, not while the buffer is edited.
                self.session.save(&uri).map_err(|e| format!("{e:?}"))?;
                self.setup[0].clone_from(text);

                Ok(Op::Settings {
                    text: before,
                })
            }
        }
    }

    fn send(&mut self, doc: usize, changes: &[TextChange]) -> Result<(), String> {
        self.versions[doc] += 1;
        self.session
            .change(&self.uris[doc], self.versions[doc], changes)
            .map_err(|e| format!("{e:?}"))?;
        self.texts[doc] = self
            .session
            .document_text(&self.uris[doc])
            .map_err(|e| format!("{e:?}"))?
            .to_string();

        Ok(())
    }

    /// The requests an editor makes after each change: diagnostics, tokens, and a hover where the
    /// edit was. They keep the server's caches in the state a user's would be in.
    fn warm(&self, clock: &mut Clock, op: &Op) {
        let doc = match op {
            Op::Change {
                doc, ..
            }
            | Op::Replace {
                doc, ..
            } => Some(*doc),
            Op::Settings {
                ..
            }
            | Op::Observe => None,
        };

        for (i, uri) in self.uris.iter().enumerate() {
            if doc.is_none() || doc == Some(i) {
                clock.run(Query::Diagnostics(uri.clone()), || {
                    drop(self.session.diagnostics(uri));
                });
            }
        }

        if let (
            Some(doc),
            Op::Change {
                edits, ..
            },
        ) = (doc, op)
            && let Some(edit) = edits.first()
        {
            let uri = &self.uris[doc];
            let at = edit.start;

            clock.run(Query::Hover(uri.clone(), at), || {
                drop(self.session.hover(uri, at));
            });
            clock.run(Query::Tokens(uri.clone()), || {
                drop(self.session.semantic_tokens(uri));
            });
        }
    }

    fn observe(&self, session: &Session, texts: &[String], clock: &mut Clock) -> Vec<Observed> {
        self.uris
            .iter()
            .zip(texts)
            .map(|(uri, text)| {
                let snapshot = Snapshot::take(clock, session, uri, text, self.probes);
                let whole = Range {
                    start: Position::default(),
                    end: pos_of(text, text.len()),
                };
                let symbols = clock.run(Query::Symbols(uri.clone()), || {
                    answer(session.document_symbols(uri))
                });
                let inlay = clock.run(Query::InlayHints(uri.clone(), whole), || {
                    answer(session.inlay_hints(uri, whole))
                });

                Observed {
                    snapshot,
                    extra: Extra {
                        symbols: symbols.map(|s| s.iter().map(|x| format!("{x:?}")).collect()),
                        inlay: inlay.map(|h| sorted_debug(&h)),
                    },
                }
            })
            .collect()
    }

    /// The first difference between the edited server and a fresh one on the same texts; `None`
    /// when they agree, or when the edited one left a literal out of its analysis on purpose.
    pub(super) fn compare(&self, clock: &mut Clock) -> Option<String> {
        let ours = self.observe(&self.session, &self.texts, clock);

        for (i, o) in ours.iter().enumerate() {
            if stale_damage(&o.snapshot, &self.texts[i]) {
                return Some(format!(
                    "{}: reports an incomplete lexical edit for text that lexes",
                    self.uris[i].as_str()
                ));
            }

            if let Ok(diagnostics) = &o.snapshot.diagnostics
                && let Some(problem) = sanity(&self.texts[i], diagnostics)
            {
                return Some(format!("{}: {problem}", self.uris[i].as_str()));
            }
        }

        if ours.iter().any(|o| omits_literal(&o.snapshot))
            || any_omits_literal(&self.session, &self.uris)
        {
            return None;
        }

        let setup: Vec<(DocumentUri, String)> = self
            .input
            .setup
            .iter()
            .zip(&self.setup)
            .map(|((u, _), t)| (u.clone(), t.clone()))
            .collect();
        let current = Input {
            setup,
            docs: self.uris.iter().cloned().zip(self.texts.clone()).collect(),
            environment: self.input.environment,
        };
        let fresh = open_session(&current, &self.texts).ok()?;
        let mut reference = self.observe(&fresh, &self.texts, clock);

        // While a document does not parse, a hover the server cannot map to an older compile is
        // the declaration as written, with a note that types wait for the text to parse; a
        // session that never had a compile makes one of the broken text. Which of the two
        // answers depends on the history, by design, so such a hover is not compared.
        for (mine, theirs) in ours.iter().zip(reference.iter_mut()) {
            let broken = mine.snapshot.diagnostics.as_ref().is_ok_and(|d| {
                d.iter()
                    .any(|x| x.code == jai_language_server::DiagnosticCode::Parser)
            });

            if !broken {
                continue;
            }

            for (x, y) in mine
                .snapshot
                .probes
                .iter()
                .zip(theirs.snapshot.probes.iter_mut())
            {
                if let Ok(Some(h)) = &x.hover
                    && h.contents.value.contains("Source syntax declaration")
                {
                    y.hover.clone_from(&x.hover);
                }
            }
        }

        // Type hints are kept through a syntax error on purpose (the last good ones stay until the
        // text checks again), so they are compared only while nothing has an error.
        let has_error = ours.iter().any(|o| {
            o.snapshot.diagnostics.as_ref().is_ok_and(|d| {
                d.iter()
                    .any(|x| x.severity == jai_language_server::DiagnosticSeverity::Error)
            })
        });

        for (i, (a, b)) in reference.iter().zip(&ours).enumerate() {
            let name = self.uris[i].as_str();

            if let Some(d) = snapshot_difference(&a.snapshot, &b.snapshot) {
                return Some(format!("{name}: {d}"));
            }

            for (what, x, y) in [
                ("document symbols", &a.extra.symbols, &b.extra.symbols),
                ("inlay hints", &a.extra.inlay, &b.extra.inlay),
            ] {
                if x != y && !(what == "inlay hints" && has_error) {
                    return Some(format!(
                        "{name}: {what} differ:\n  fresh {x:?}\n  edited {y:?}"
                    ));
                }
            }
        }

        None
    }
}

/// Runs scenarios against one server, comparing it with fresh ones.
pub(super) struct Fuzz<'a, C: Choices> {
    pub(super) world: World<'a>,
    pub(super) config: Config,
    pub(super) choices: C,
    pub(super) clock: Clock,
    pub(super) script: Vec<Action>,
    pub(super) report: IncReport,
    /// The text of every document when the script began.
    original: Vec<String>,
}

impl<'a, C: Choices> Fuzz<'a, C> {
    fn new(input: &'a Input<'a>, config: Config, choices: C) -> Result<Self, String> {
        let world = World::new(input, config.full_probes)?;
        let mut clock = Clock::new(config.budget, config.hang);

        // The first answers fill the caches an edit patches.
        world.observe(&world.session, &world.texts, &mut clock);

        Ok(Self {
            original: world.texts.clone(),
            world,
            clock,
            config,
            choices,
            script: Vec::new(),
            report: IncReport::default(),
        })
    }

    pub(super) fn done(&self) -> bool {
        self.report.failures.len() >= self.config.max_failures
            || self.clock.past(self.config.deadline)
    }

    /// Sends an edit and asks what an editor asks next; the edit that undoes it.
    pub(super) fn act(&mut self, label: impl Into<String>, op: Op) -> Option<Op> {
        let undo = self.world.apply(&op);

        self.script.push(Action {
            label: label.into(),
            op: op.clone(),
        });

        match undo {
            Ok(undo) => {
                self.report.edits += 1;
                self.world.warm(&mut self.clock, &op);
                Some(undo)
            }
            Err(message) => {
                // A refused edit is the server's to explain only when its text went wrong.
                if message.starts_with("the server holds") {
                    self.fail(format!("after `{}`: {message}", self.script.len()));
                }

                None
            }
        }
    }

    /// Compares with a fresh server; records a failure when they differ.
    pub(super) fn check(&mut self, what: &str) {
        if self.done() {
            return;
        }

        self.report.checks += 1;
        self.script.push(Action {
            label: what.to_string(),
            op: Op::Observe,
        });

        if let Some(difference) = self.world.compare(&mut self.clock) {
            self.fail(format!("{what}: {difference}"));
        }
    }

    fn fail(&mut self, message: String) {
        self.report.failures.push(Failure {
            message,
            script: self.script.clone(),
            minimised: None,
        });
    }

    fn run(mut self) -> IncReport {
        for _ in 0..self.config.scenarios {
            if self.done() || self.choices.exhausted() {
                break;
            }

            self.scenario();
        }

        let input = self.world.input;
        let config = self.config.clone();
        let work = self.world.session.compile_work();

        self.report.declarations = work.declarations;
        self.report.fallbacks = work.fallbacks;

        for failure in &mut self.report.failures {
            failure.minimised = minimise(input, &failure.script, &config, &failure.message);
        }

        self.report
    }

    /// The documents' texts when the script began.
    #[allow(dead_code)]
    pub(super) fn original(&self) -> &[String] {
        &self.original
    }
}

/// Runs scenarios over `input` until `config.scenarios` of them have run, the choices are used
/// up, a failure is found or the deadline passes.
pub(crate) fn run_incremental(
    input: &Input<'_>,
    config: Config,
    choices: impl Choices,
) -> IncReport {
    match Fuzz::new(input, config, choices) {
        Ok(fuzz) => fuzz.run(),
        Err(e) => IncReport {
            failures: vec![Failure {
                message: format!("could not open the documents: {e}"),
                script: Vec::new(),
                minimised: None,
            }],
            ..IncReport::default()
        },
    }
}

/// Sends `script` to a server opened on `input`, with the requests an editor makes after each
/// edit, then compares it with a fresh one: the difference, if there is one.
pub(crate) fn replay(input: &Input<'_>, script: &[Action], config: &Config) -> Option<String> {
    let mut world = World::new(input, config.full_probes).ok()?;
    let mut clock = Clock::new(config.budget, None);

    world.observe(&world.session, &world.texts, &mut clock);

    for action in script {
        if matches!(action.op, Op::Observe) {
            world.observe(&world.session, &world.texts, &mut clock);
        } else if world.apply(&action.op).is_ok() {
            world.warm(&mut clock, &action.op);
        }
    }

    world.compare(&mut clock)
}

/// What a difference is about: the answer that differs.
fn difference_kind(difference: &str) -> Option<&'static str> {
    [
        "diagnostics differ",
        "semantic tokens differ",
        "definition at",
        "hover at",
        "different number of probes",
        "probe positions differ",
    ]
    .into_iter()
    .find(|kind| difference.contains(kind))
}

/// The messages of the diagnostics a difference prints, sorted and without repeats: two
/// differences in diagnostics are the same one when they are about the same messages.
fn diagnostic_messages(difference: &str) -> Vec<&str> {
    let mut found: Vec<&str> = difference
        .split("message: \"")
        .skip(1)
        .filter_map(|rest| rest.split_once("\", related").map(|(message, _)| message))
        .collect();

    found.sort_unstable();
    found.dedup();
    found
}

/// The fewest of `script`'s edits that still leave the edited server different from a fresh one,
/// by delta debugging. `None` when the whole script does not show a difference.
fn minimise(
    input: &Input<'_>,
    script: &[Action],
    config: &Config,
    message: &str,
) -> Option<Vec<Action>> {
    let started = std::time::Instant::now();
    let budget = std::time::Duration::from_mins(15);
    // The shorter script has to differ in the same kind of answer: one that differs elsewhere
    // is another bug, and would replace the one that was found.
    let kind = (difference_kind(message), diagnostic_messages(message));
    let fails = |actions: &[Action]| {
        started.elapsed() < budget
            && replay(input, actions, config)
                .is_some_and(|d| (difference_kind(&d), diagnostic_messages(&d)) == kind)
    };

    if script.is_empty() || !fails(script) {
        return None;
    }

    let mut rest = script.to_vec();
    let mut chunks = 2;

    while rest.len() >= 2 {
        let size = rest.len().div_ceil(chunks);
        let mut reduced = false;

        for from in (0..rest.len()).step_by(size) {
            let mut candidate = rest.clone();

            candidate.drain(from..(from + size).min(rest.len()));

            if !candidate.is_empty() && fails(&candidate) {
                rest = candidate;
                chunks = (chunks - 1).max(2);
                reduced = true;

                break;
            }
        }

        if !reduced {
            if chunks >= rest.len() {
                break;
            }

            chunks = (chunks * 2).min(rest.len());
        }
    }

    let mut i = 0;

    while i < rest.len() && rest.len() > 1 {
        let mut candidate = rest.clone();

        candidate.remove(i);

        if fails(&candidate) {
            rest = candidate;
        } else {
            i += 1;
        }
    }

    Some(rest)
}
