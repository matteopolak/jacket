//! Queries over a finished analysis: diagnostics, hovers, names and completions.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jaic::fxhash::HashSet;
use jaic::ide::IdeName;
use jaic::intern::Sym;
use jaic::source::{FileId, Span, Suggestion};

use super::compile::{find_file, find_files};
use super::doc_map::Place;
use super::{Analysis, Decl, Enriched, HoverFacts};
#[cfg(feature = "testing")]
use super::{SemanticAnalysisContext, SemanticCoverage, SemanticPath};

/// How many of a program's first errors get their render-time help (see
/// `Analysis::check_findings`) for the editor.
const ENRICHED_ERRORS: usize = 50;

/// A compile error or warning placed in one file.
pub(crate) struct CheckFinding {
    /// The byte range it is shown at.
    pub start: usize,
    pub end: usize,
    /// The message with its unlocated notes and help lines, as the editor shows it.
    pub display: String,
    /// How serious it is: an error, a warning, or a note a metaprogram reported.
    pub severity: jaic::diagnostics::Severity,
    /// What the compiler calls the problem.
    pub code: jaic::diagnostics::Code,
    /// A use of a declaration marked `#deprecated`: the editor strikes it through.
    pub deprecated: bool,
    /// Notes that have a location.
    pub related: Vec<Related>,
    /// What can fix it, for the quick fixes.
    pub suggestions: Vec<Suggestion>,
}

/// A located note of a finding: a place in any compiled file.
pub(crate) struct Related {
    pub path: String,
    pub text: Arc<str>,
    pub start: usize,
    pub end: usize,
    pub message: String,
}

/// What a compile-time evaluation (a `#run`, a constant that needed the interpreter...) of the
/// program cost, summed over the times the compile ran it.
pub(crate) struct EvalCost {
    pub path: String,
    pub text: Arc<str>,
    /// The byte range of the code that was evaluated.
    pub start: usize,
    pub end: usize,
    pub steps: u64,
    pub elapsed: std::time::Duration,
}

/// Which limit stopped compile-time code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LimitKind {
    /// One evaluation ran out of its block budget.
    Budget,
    /// The whole check ran past its time limit.
    Time,
}

/// A compile-time evaluation or check that a limit stopped, found by a compile.
pub(crate) struct LimitHit {
    pub kind: LimitKind,
    pub path: String,
    pub text: Arc<str>,
    pub start: usize,
    pub end: usize,
    /// The first line of the diagnostic.
    pub message: String,
}

/// The limits `compiler` and `errors` (a compile's) ran into.
pub(super) fn limit_hits(
    compiler: &jaic::sema::Compiler,
    errors: &[jaic::diagnostics::Diagnostic],
) -> Vec<LimitHit> {
    let found = errors
        .iter()
        .filter(|d| d.code == jaic::diagnostics::Code::ExecutionBudgetExhausted)
        .map(|d| (LimitKind::Budget, d))
        .chain(
            compiler
                .diag
                .warnings
                .iter()
                .filter(|d| d.code == jaic::diagnostics::Code::CheckingTimeLimit)
                .map(|d| (LimitKind::Time, d)),
        );

    found
        .filter_map(|(kind, d)| {
            let file = compiler.src.sources.try_get(d.span.file)?;

            Some(LimitHit {
                kind,
                path: file.path.to_string(),
                text: file.text.clone(),
                start: d.span.start as usize,
                end: d.span.end as usize,
                message: d.message.lines().next().unwrap_or_default().to_string(),
            })
        })
        .collect()
}

impl Analysis {
    /// Filesystem sources retained by the entry and its build-created programs whose path
    /// `keep` accepts (the library's thousands are left out before they are copied and sorted).
    pub(crate) fn workspace_sources(
        &self,
        folders: &[PathBuf],
    ) -> Arc<BTreeMap<PathBuf, Arc<str>>> {
        let sources: usize = self
            .polymorph_compilers()
            .map(|(compiler, _)| compiler.src.sources.len())
            .sum();

        if let Some((seen, count, files)) = &*self.workspace.borrow()
            && seen == folders
            && *count == sources
        {
            return files.clone();
        }

        let files: BTreeMap<PathBuf, Arc<str>> = self
            .polymorph_compilers()
            .flat_map(|(compiler, _)| {
                (0..compiler.src.sources.len() as u32).filter_map(|id| {
                    let source = compiler.src.sources.get(FileId(id));

                    source
                        .path
                        .as_file()
                        .filter(|path| folders.iter().any(|dir| path.starts_with(dir)))
                        // The stub that imports a module root is the server's, not a file.
                        .filter(|path| !path.ends_with(jaic::project::MODULE_ROOT_STUB))
                        .map(|path| (path.to_path_buf(), source.text.clone()))
                })
            })
            .collect();
        let files = Arc::new(files);

        *self.workspace.borrow_mut() = Some((folders.to_vec(), sources, files.clone()));
        files
    }

    /// The syntax diagnostics of the closed workspace file `path` it read, made beside the
    /// compile (see `Cache::set_syntax`).
    pub(crate) fn closed_syntax(&self, path: &Path) -> Option<&Arc<super::ClosedSyntax>> {
        self.closed_syntax.get(path)
    }

    /// Which inputs it was compiled from (see `Cache::warm_lints`).
    pub(crate) fn key(&self) -> u64 {
        self.key
    }

    /// Whether a declaration was replaced in this compile since its check. The spans of such a
    /// declaration do not come out of settling the way a fresh check's do, so the next edit of
    /// declarations is made from a compile that was not settled in between.
    pub(crate) fn declarations_edited(&self) -> bool {
        self.declarations_edited
    }

    /// Whether some file of `groups` has no lints found yet, or a library body the lints read
    /// is left unchecked.
    pub(crate) fn lints_missing(&self, groups: &[(jailint::config::Config, Vec<PathBuf>)]) -> bool {
        let missing = |compiler: &jaic::sema::Compiler,
                       cache: &BTreeMap<FileId, Vec<jailint::Lint>>| {
            compiler.bodies_deferred()
                || groups.iter().any(|(_, paths)| {
                    find_files(compiler, paths)
                        .iter()
                        .any(|f| !cache.contains_key(f))
                })
        };

        missing(&self.compiler, &self.lints)
            || self.others.iter().any(|o| missing(&o.compiler, &o.lints))
    }

    /// Batch files sharing settings so interprocedural lint summaries are built once per
    /// program, rather than once for each newly opened document. Each file's lints are kept as
    /// soon as the file is done, so a pass that is stopped and run again skips what it finished
    /// and only repeats the shared summaries.
    pub(crate) fn warm_lints(
        &mut self,
        groups: &[(jailint::config::Config, Vec<PathBuf>)],
    ) -> bool {
        fn program(
            compiler: &mut jaic::sema::Compiler,
            complete: bool,
            cache: &mut BTreeMap<FileId, Vec<jailint::Lint>>,
            summaries: &jailint::ProgramSummaries,
            groups: &[(jailint::config::Config, Vec<PathBuf>)],
        ) -> bool {
            // The lints read the bodies of what the code calls: those are checked even when no
            // file is left to lint (a document that does not parse is not linted), so what the
            // compile holds does not depend on which documents parse.
            compiler.lower_deferred_bodies();

            if jaic::interrupt::fired() {
                return false;
            }

            for (config, paths) in groups {
                let files = find_files(compiler, paths);
                let todo: std::collections::BTreeSet<_> = files
                    .iter()
                    .copied()
                    .filter(|f| !cache.contains_key(f))
                    .collect();

                if todo.is_empty() {
                    continue;
                }

                let done = jailint::lint_each(
                    compiler,
                    jailint::Pass::new(summaries, complete),
                    &files,
                    &jailint::config::Configs::new(config),
                    &|file| todo.contains(&file),
                    &mut |file, found| {
                        cache.insert(file, found);
                    },
                );

                if !done || jaic::interrupt::fired() {
                    return false;
                }
            }

            true
        }

        if !program(
            &mut self.compiler,
            self.complete,
            &mut self.lints,
            &self.summaries,
            groups,
        ) {
            return false;
        }

        for other in &mut self.others {
            if !program(
                &mut other.compiler,
                other.complete,
                &mut other.lints,
                &other.summaries,
                groups,
            ) {
                return false;
            }
        }

        true
    }

    /// The top-level compile-time evaluations of the program and of the programs its
    /// metaprogram built, costliest first. A run inside another counts in the one around it.
    pub(crate) fn evaluation_costs(&self) -> Vec<EvalCost> {
        let mut sums: BTreeMap<(String, usize, usize), EvalCost> = BTreeMap::new();

        for (i, (compiler, _)) in self.polymorph_compilers().enumerate() {
            for run in &compiler.meta.perf.runs {
                let (Some(steps), true) = (run.steps, run.outermost) else {
                    continue;
                };
                // Only the answering program's compile may have replaced bodies since.
                let located = if i == 0 {
                    self.location(run.span)
                } else {
                    compiler.src.sources.try_get(run.span.file).map(|file| {
                        (
                            file.path.to_string(),
                            file.text.clone(),
                            run.span.start as usize,
                            run.span.end as usize,
                        )
                    })
                };
                let Some((path, text, start, end)) = located else {
                    continue;
                };
                let entry = sums
                    .entry((path.clone(), start, end))
                    .or_insert_with(|| EvalCost {
                        path,
                        text,
                        start,
                        end,
                        steps: 0,
                        elapsed: std::time::Duration::ZERO,
                    });

                entry.steps += steps;
                entry.elapsed += run.elapsed;
            }
        }

        let mut costs: Vec<EvalCost> = sums.into_values().collect();

        costs.sort_by_key(|c| std::cmp::Reverse((c.steps, c.elapsed)));
        costs
    }

    /// The paths the compile asked about so far, and a hash of each open text among them.
    /// What the compile and the queries since have read.
    pub(crate) fn reads_snapshot(&self) -> super::Reads {
        self.reads.borrow().clone()
    }

    pub(crate) fn inputs_read(&self) -> (super::Reads, BTreeMap<PathBuf, u64>) {
        let reads = self.reads.borrow().clone();
        let buffers = self
            .files
            .iter()
            .filter(|(path, _)| reads.concerns(path))
            .map(|(path, bytes)| (path.clone(), super::text_hash(bytes)))
            .collect();

        (reads, buffers)
    }

    pub(crate) fn polymorph_compilers(
        &self,
    ) -> impl Iterator<Item = (&jaic::sema::Compiler, bool)> {
        std::iter::once((&self.compiler, self.complete))
            .chain(self.others.iter().map(|p| (&p.compiler, p.complete)))
    }

    /// Trade places with `others[at]`: its program answers, and the one that did waits there.
    pub(super) fn answer_from(&mut self, at: usize) {
        let other = &mut self.others[at];

        std::mem::swap(&mut self.compiler, &mut other.compiler);
        std::mem::swap(&mut self.entry, &mut other.entry);
        std::mem::swap(&mut self.complete, &mut other.complete);
        std::mem::swap(&mut self.errors, &mut other.errors);
        std::mem::swap(&mut self.lints, &mut other.lints);
        std::mem::swap(&mut self.summaries, &mut other.summaries);
        std::mem::swap(&mut self.enriched, &mut other.enriched);
        std::mem::swap(&mut self.edits, &mut other.edits);
        self.found.borrow_mut().clear();
    }

    /// Answer from the program that compiled `path`: the compiled root's own, or one a
    /// metaprogram built. The answering program stays when it compiled `path` too (a module
    /// both import).
    pub(crate) fn focus(&mut self, path: &Path) {
        if self.others.is_empty() || self.file(path).is_some() {
            return;
        }

        let Some(at) = self
            .others
            .iter()
            .position(|p| find_file(&p.compiler, path).is_some())
        else {
            return;
        };

        self.answer_from(at);
    }

    /// The `unportable_run` findings of the program and of the programs its metaprogram built,
    /// in whatever file.
    pub(crate) fn unportable_runs(
        &self,
        config: &jailint::config::Config,
    ) -> Vec<jailint::RunLint> {
        let configs = jailint::config::Configs::new(config);

        std::iter::once(&self.compiler)
            .chain(self.others.iter().map(|o| &o.compiler))
            .flat_map(|compiler| jailint::unportable_runs(compiler, &configs))
            .collect()
    }

    /// jailint's findings in `path` (computed once per compile).
    pub(crate) fn lints(
        &mut self,
        path: &Path,
        config: &jailint::config::Config,
    ) -> Option<Vec<jailint::Lint>> {
        let file = self.file(path)?;

        if let Some(found) = self.lints.get(&file) {
            return Some(found.clone());
        }

        // The lints read the file's tree and text whole: they wait for the replaced bodies to
        // be settled (`warm_lints` does that first).
        if !self.edits.is_empty() {
            return None;
        }

        // The lints read the bodies of what the code calls.
        self.compiler.lower_deferred_bodies();

        if jaic::interrupt::fired() {
            return None;
        }

        let found = jailint::lint_files(
            &mut self.compiler,
            jailint::Pass::new(&self.summaries, self.complete),
            &[file],
            &jailint::config::Configs::new(config),
        );

        // A stopped lint pass must be retried even though the semantic compile is complete.
        if jaic::interrupt::fired() {
            return None;
        }

        self.lints.insert(file, found.clone());
        Some(found)
    }

    /// The findings in `path` of the rules `jaic` owns, which read only what the compile
    /// recorded: they are ready as soon as it is in, before the lint pass has run.
    pub(crate) fn meaning_lints(
        &mut self,
        path: &Path,
        config: &jailint::config::Config,
    ) -> Option<Vec<jailint::Lint>> {
        let file = self.file(path)?;

        // The lints read the file's tree and text whole: they wait for the replaced bodies to
        // be settled.
        if !self.edits.is_empty() {
            return None;
        }

        let found = jailint::lint_meaning(
            &mut self.compiler,
            self.summaries.imports(),
            self.complete,
            &[file],
            &jailint::config::Configs::new(config),
        );

        (!jaic::interrupt::fired()).then_some(found)
    }

    /// The spans (start, end) in `path` of the compile errors of `code`.
    pub(crate) fn check_error_spans(
        &self,
        path: &Path,
        code: jaic::diagnostics::Code,
    ) -> Vec<(usize, usize)> {
        let Some(file) = self.file(path) else {
            return Vec::new();
        };

        self.errors
            .iter()
            .filter(|e| e.code == code)
            .filter_map(|e| self.doc_span(e.span).filter(|s| s.file == file))
            .map(|s| (s.start as usize, s.end as usize))
            .collect()
    }

    /// Where `file` uses something marked `#deprecated`, in its text now.
    pub(crate) fn deprecated_uses(&mut self, file: FileId) -> Vec<(usize, usize)> {
        self.check_findings_in(file)
            .into_iter()
            .filter(|f| f.deprecated)
            .map(|f| (f.start, f.end))
            .collect()
    }

    /// The compile errors and warnings located in `path`, each at its own span when that is in
    /// the file, else at the first of its notes that is (a module procedure the file called).
    /// Errors come first, then warnings.
    pub(crate) fn check_findings(&mut self, path: &Path) -> Vec<CheckFinding> {
        let Some(file) = self.file(path) else {
            return Vec::new();
        };

        self.check_findings_in(file)
    }

    /// The findings in the generated source (`add_build_string`, `#import,string`) whose text
    /// is `text`, from the program that made it: this one or one a metaprogram built. `None`
    /// when no program here has it.
    pub(crate) fn generated_findings(&mut self, text: &str) -> Option<Vec<CheckFinding>> {
        let in_virtual = |compiler: &jaic::sema::Compiler| {
            let sources = &compiler.src.sources;

            (0..sources.len() as u32).map(FileId).find(|&id| {
                let source = sources.get(id);

                source.path.is_virtual() && *source.text == *text
            })
        };

        if let Some(file) = in_virtual(&self.compiler) {
            return Some(self.check_findings_in(file));
        }

        let at = self
            .others
            .iter()
            .position(|p| in_virtual(&p.compiler).is_some())?;

        self.answer_from(at);
        let file = in_virtual(&self.compiler)?;

        Some(self.check_findings_in(file))
    }

    /// `d` with the help of `Compiler::with_name_suggestion`, kept for the next time it is asked
    /// for as long as nothing it depends on has changed.
    fn suggestion(
        &self,
        d: &jaic::diagnostics::Diagnostic,
    ) -> Option<jaic::diagnostics::Diagnostic> {
        // The answering program's names are what the help reads. The help for a local depends on
        // the uses anywhere in the program, which an edit can change without changing a name.
        if !self.others.is_empty() || matches!(d.data, jaic::diagnostics::Data::Local(_)) {
            return self.compiler.with_name_suggestion(d);
        }

        let key = (d.code, d.span, d.message.clone(), d.notes.clone());

        if let Some((_, known)) = self.suggested.borrow().get(&key) {
            return known.clone();
        }

        let made = self.compiler.with_name_suggestion(d);
        let wanted = self.compiler.src.sources.snippet(d.span).to_string();

        self.suggested
            .borrow_mut()
            .insert(key, (wanted, made.clone()));
        made
    }

    /// Takes back the help worked out for what an edit changed: whatever it names that lies in
    /// `replaced`, and, when the edit declared or took away `names` (all of them procedures
    /// and constants if `plain`, else types and macros too, which decide more than a name), the
    /// help for a word that is one of them or near one (`jaic::suggest::closest`).
    pub(crate) fn forget_suggestions(&mut self, names: &[String], plain: bool, replaced: &[Span]) {
        let mut suggested = self.suggested.borrow_mut();

        if !plain {
            suggested.clear();

            return;
        }

        suggested.retain(|(_, span, ..), (wanted, _)| {
            !replaced
                .iter()
                .any(|r| r.file == span.file && r.start <= span.start && span.end <= r.end)
                && !names.iter().any(|name| {
                    name == wanted
                        || jaic::suggest::closest(wanted, std::iter::once(name.as_str())).is_some()
                })
        });
    }

    fn check_findings_in(&mut self, file: FileId) -> Vec<CheckFinding> {
        if self.enriched.is_none() {
            // The render-time help (similar names, the imports that declare a name) of the
            // first errors: working out each one reads the standard library.
            // The first by place in the text, not by the order the compile found them in: an
            // edit made in place finds them in another order than a check of the program does.
            let mut by_place: Vec<usize> = (0..self.errors.len()).collect();

            by_place.sort_by_cached_key(|&i| {
                let e = &self.errors[i];
                let span = self.doc_span(e.span).unwrap_or(e.span);

                (
                    self.compiler
                        .src
                        .sources
                        .try_get(span.file)
                        .map_or_else(String::new, |f| f.path.to_string()),
                    span.start,
                    span.end,
                    e.message.clone(),
                )
            });

            let mut rank = vec![0; self.errors.len()];

            for (place, &i) in by_place.iter().enumerate() {
                rank[i] = place;
            }

            let errors = self
                .errors
                .iter()
                .enumerate()
                .map(|(i, e)| {
                    // Finding the modules for an operator is one lookup in the index.
                    let wanted = rank[i] < ENRICHED_ERRORS
                        || matches!(e.data, jaic::diagnostics::Data::Operator(_));

                    wanted
                        .then(|| self.suggestion(e))
                        .flatten()
                        .unwrap_or_else(|| e.clone())
                })
                .collect();
            let mut silencer = jaic::suppress::Silencer::default();
            let warnings = self
                .compiler
                .diag
                .warnings
                .iter()
                .filter(|w| !silencer.silences(&self.compiler, w))
                .map(|w| self.suggestion(w).unwrap_or_else(|| w.clone()))
                .collect();

            self.enriched = Some(Enriched {
                errors,
                warnings,
            });
        }

        let Some(Enriched {
            errors,
            warnings,
        }) = &self.enriched
        else {
            return Vec::new();
        };
        let errors = errors.as_slice();
        let tagged = errors
            .iter()
            .map(|d| (d, false))
            .chain(warnings.iter().map(|d| (d, true)));
        let mut out: Vec<CheckFinding> = tagged
            .filter_map(|(d, warning)| self.finding(file, d, warning))
            .collect();

        // One finding for an error every instance of a procedure has: the one whose notes are
        // first in the text, for the order the compile found them in depends on how it got here
        // (a replaced body's errors come after the others), and the answer must not.
        out.sort_by_cached_key(|f| {
            let notes: Vec<_> = (f.related.iter())
                .map(|r| (r.path.clone(), r.start, r.end))
                .collect();

            (
                f.severity != jaic::diagnostics::Severity::Error,
                notes.is_empty(),
                notes,
            )
        });

        let mut seen = HashSet::default();

        out.retain(|f| seen.insert((f.start, f.end, f.display.clone())));
        // In source order, errors before warnings.
        out.sort_by_key(|f| (f.start, f.end));
        out
    }

    fn finding(
        &self,
        file: FileId,
        d: &jaic::diagnostics::Diagnostic,
        warning: bool,
    ) -> Option<CheckFinding> {
        // Where a span is in the file's text now.
        let at = |span: Span| {
            let span = self.doc_span(span).filter(|s| s.file == file)?;

            Some((span.start as usize, span.end as usize))
        };
        let here = at(d.span).is_some();

        // A problem in another source of the project shows in that file, at its own span: here
        // it would be an error at a place that is not wrong (the declaration a call mismatched).
        if !here
            && self
                .doc_span(d.span)
                .is_some_and(|s| s.file != file && self.compiler.ide_records_source(s.file))
        {
            return None;
        }

        // A diagnostic in code the project does not hold (a module's) shows at its first note in
        // this file, with that note's text.
        let at_note = (!here)
            .then(|| {
                d.secondary_labels()
                    .iter()
                    .chain(&d.notes)
                    .find(|(span, _)| at(*span).is_some())
            })
            .flatten();
        let (span, base) = match at_note {
            Some((span, note)) => (*span, format!("{}\n{note}", d.message)),
            None if here => (d.span, d.message.clone()),
            None => return None,
        };
        let (start, end) = at(span)?;
        let mut display = base.clone();
        let mut related = Vec::new();

        for (span, note) in d.secondary_labels().iter().chain(&d.notes) {
            if at_note.is_some_and(|(at, _)| at == span) {
                continue;
            }

            match self.location(*span) {
                Some((path, text, start, end)) => related.push(Related {
                    path,
                    text,
                    start,
                    end,
                    message: note.clone(),
                }),
                None => display.push_str(&format!("\nnote: {note}")),
            }
        }

        for suggestion in d.suggestions().iter().filter(|s| s.listed) {
            display.push_str(&format!("\nhelp: {}", suggestion.title));
        }

        for help in &d.help {
            display.push_str(&format!("\nhelp: {help}"));
        }

        // Edits in another file cannot be applied to this one, and an import goes to the file
        // the diagnostic is in. Each edit is placed in the text now, like the finding.
        let suggestions = d
            .suggestions()
            .iter()
            .filter(|s| here || s.imports().next().is_none())
            .filter_map(|s| {
                let mut s = s.clone();

                for edit in &mut s.edits {
                    if let jaic::source::Edit::Replace {
                        span, ..
                    } = edit
                    {
                        let (start, end) = at(*span)?;

                        *span = Span {
                            file,
                            start: start as u32,
                            end: end as u32,
                        };
                    }
                }

                Some(s)
            })
            .collect();

        Some(CheckFinding {
            start,
            end,
            display,
            severity: if warning {
                d.severity
            } else {
                jaic::diagnostics::Severity::Error
            },
            code: d.code,
            deprecated: d.code == jaic::diagnostics::Code::DeprecatedUse,
            related,
            suggestions,
        })
    }

    /// `offset` of `path` is code this compile skipped for its target: the file is not part of
    /// it, or an `#if` on `OS` or `CPU` did not take the branch it is in.
    pub(crate) fn skipped(&self, path: &Path, offset: usize) -> bool {
        self.skipped_span(path, offset).is_some()
    }

    /// The byte range around `offset` of `path` this compile did not check: an `#if` branch on
    /// `OS` or `CPU` it did not take, or the whole file when the compile did not reach it.
    pub(crate) fn skipped_span(&self, path: &Path, offset: usize) -> Option<(usize, usize)> {
        let Some((file, at)) = self.at(path, offset) else {
            return Some((0, usize::MAX));
        };
        let skipped = self.compiler.ed.facts().and_then(|ide| {
            ide.skipped
                .iter()
                .find(|s| s.file == file && s.start <= at && at <= s.end)
                .copied()
        })?;
        let span = self.doc_span(skipped)?;

        Some((span.start as usize, span.end as usize))
    }

    /// `offset` of `path` is in an `#if` arm or `ifx` branch no evaluation of this compile ran,
    /// or in a file it did not reach: another program that includes the file may run it.
    pub(crate) fn in_unrun_branch(&self, path: &Path, offset: usize) -> bool {
        let Some((file, at)) = self.at(path, offset) else {
            return true;
        };

        self.compiler.ed.facts().is_some_and(|ide| {
            ide.branch_sites()
                .any(|(span, ran)| !ran && span.file == file && span.start <= at && at <= span.end)
        })
    }

    /// Byte ranges of `path` that follow an exit, or sit in a branch or loop a condition rules
    /// out whatever the target or build. A procedure analysed once per instance counts only
    /// where every instance agrees. Ranges inside an inactive arm are left to `inactive`.
    pub(crate) fn unreachable(&self, path: &Path) -> Vec<(usize, usize)> {
        let inactive = self.inactive(path);
        let mut found = self.dead_ranges(path);

        found.extend(self.untaken_arms(path, false));

        outermost(
            found
                .into_iter()
                .filter(|d| !inactive.iter().any(|i| i.0 <= d.0 && d.1 <= i.1))
                .collect(),
        )
    }

    /// Byte ranges of `path` in `#if` arms not taken because of what the target or build
    /// decides (`OS`, a type's size, a module parameter, a constant made from one): another
    /// build compiles them, so they are not dead code.
    pub(crate) fn inactive(&self, path: &Path) -> Vec<(usize, usize)> {
        outermost(self.untaken_arms(path, true))
    }

    /// The untaken arms of `path` whose choice does (`by_target`) or does not follow the
    /// target or build. A polymorphic procedure's arms are left out, since the callers so far
    /// may all rule one out.
    fn untaken_arms(&self, path: &Path, by_target: bool) -> Vec<(usize, usize)> {
        let (Some(file), Some(ide)) = (self.file(path), self.compiler.ed.facts()) else {
            return Vec::new();
        };
        let polymorphic = self.compiler.ide_polymorphic_bodies();

        ide.branch_sites()
            .filter(|(s, ran)| !*ran && ide.branch_follows_target(*s) == by_target)
            .map(|(s, _)| s)
            .filter(|s| {
                !polymorphic
                    .iter()
                    .any(|b| b.file == s.file && b.start <= s.start && s.end <= b.end)
            })
            .filter(|s| s.start < s.end)
            .filter_map(|s| self.doc_span(s).filter(|s| s.file == file))
            .map(|s| (s.start as usize, s.end as usize))
            .collect()
    }

    /// Ranges of `path` after an exit or ruled out by a condition, apart from `#if` arms.
    fn dead_ranges(&self, path: &Path) -> Vec<(usize, usize)> {
        let (Some(file), Some(ide)) = (self.file(path), self.compiler.ed.facts()) else {
            return Vec::new();
        };

        ide.dead_run_sites()
            .filter(|((body, _), count)| ide.evals_of(*body) == Some(*count))
            .map(|((_, run), _)| run)
            .filter(|s| s.start < s.end)
            .filter_map(|s| self.doc_span(s).filter(|s| s.file == file))
            .map(|s| (s.start as usize, s.end as usize))
            .collect()
    }

    /// Bodies were replaced since the check (see `at`).
    pub(crate) fn is_edited(&self) -> bool {
        !self.edits.is_empty() || self.others.iter().any(|p| !p.edits.is_empty())
    }

    /// Where this compile's spans of `file` are in its text now: through the bodies replaced
    /// in it since the check, else where they are.
    pub(crate) fn placement(&self, file: FileId) -> super::Placement {
        super::Placement {
            file,
            edits: self.edits.of(file).cloned(),
            shift: super::DocMap::none(),
        }
    }

    /// Where byte `offset` of the file at `path`, as it is now (`text`), is in the compile:
    /// in the file, or in the segment of a body replaced in it since the check.
    pub(crate) fn at(&self, path: &Path, offset: usize) -> Option<(FileId, u32)> {
        let file = self.file(path)?;
        let (file, offset) = match self.edits.of(file) {
            Some(edits) => match edits.place_in_text(offset) {
                Place::Checked(at) => (file, at),
                Place::Replaced(segment, at) => (segment, at),
            },
            None => (file, offset),
        };

        Some((file, u32::try_from(offset).ok()?))
    }

    /// `span` in the text of its file now: a span of the file whose bodies were replaced, or of
    /// a replaced body's segment, moves to the file's text now (`None` where that text was
    /// replaced since); any other stays.
    pub(crate) fn doc_span(&self, span: Span) -> Option<Span> {
        let Some(edits) = self.edits_of_part(span.file) else {
            return Some(span);
        };
        let (start, end) = edits.place(span)?;

        Some(Span {
            file: edits.file,
            start: start as u32,
            end: end as u32,
        })
    }

    /// The edits of the file `part` is: the file itself or the segment of a body replaced in it.
    fn edits_of_part(&self, part: FileId) -> Option<&super::edited::Edits> {
        if self.edits.is_empty() {
            return None;
        }

        let file = self
            .compiler
            .src
            .sources
            .try_get(part)
            .and_then(jaic::source::SourceFile::segment_of)
            .map_or(part, |s| s.of);

        self.edits.of(file)
    }

    /// `doc_span` of the spans of `names`; a doc comment with no place now is dropped.
    pub(crate) fn names_to_doc(&self, names: &mut [IdeName]) {
        for name in names {
            name.decl = self.doc_span(name.decl).unwrap_or(name.decl);
            name.docs = name.docs.and_then(|d| self.doc_span(d));
        }
    }

    pub(crate) fn file(&self, path: &Path) -> Option<FileId> {
        if let Some(&found) = self.found.borrow().get(path) {
            return found;
        }

        let found = find_file(&self.compiler, path);

        self.found.borrow_mut().insert(path.to_path_buf(), found);
        found
    }

    #[cfg(feature = "testing")]
    pub(crate) fn coverage(&self, path: &Path) -> SemanticCoverage {
        let file = self.file(path);
        let ide = self.compiler.ed.facts();

        SemanticCoverage {
            context_id: format!("{:016x}", self.key),
            analysis: SemanticAnalysisContext {
                root: Some(SemanticPath::observed(self.root.clone())),
                entry: self.entry.clone().map(SemanticPath::observed),
                import_dirs: Some(
                    self.compiler
                        .options
                        .import_paths
                        .iter()
                        .cloned()
                        .map(SemanticPath::observed)
                        .collect(),
                ),
                workspace_id: Some(self.compiler.meta.workspace),
            },
            source_loaded: file.is_some(),
            recorded_references: ide.map_or(0, |i| {
                i.refs.iter().filter(|r| Some(r.span.file) == file).count()
            }),
            recorded_fields: ide.map_or(0, |i| {
                i.field_sites()
                    .filter(|(s, _)| Some(s.file) == file)
                    .count()
            }),
            program_complete: self.complete,
            program_errors: self.errors.len(),
            target: format!(
                "{:?}/{:?}",
                self.compiler.options.os, self.compiler.options.cpu
            ),
        }
    }

    /// A span of any compiled file as (path, text, start, end) in that file's text now (see
    /// `doc_span`); `None` for a span in no file (`Span::NONE`, which builtins carry) or in text
    /// replaced since.
    pub(crate) fn location(&self, span: Span) -> Option<Decl> {
        let span = self.doc_span(span)?;
        let source = self.compiler.src.sources.try_get(span.file)?;
        let text = match self.edits.of(span.file) {
            Some(edits) => edits.text.clone(),
            None => source.text.clone(),
        };

        Some((
            source.path.to_string(),
            text,
            span.start as usize,
            span.end as usize,
        ))
    }

    /// Hover at `offset`: what it covers, its description and memory layout, and where what
    /// it describes is declared (one per line of the description for overloads).
    pub(crate) fn hover(&mut self, path: &Path, offset: usize) -> Option<HoverFacts> {
        let (file, at) = self.at(path, offset)?;
        let hover = self.compiler.ide_hover(file, at)?;
        let spans = self.compiler.ide_hover_decls(file, at);
        let span = self.doc_span(hover.span)?;
        let decls = spans
            .into_iter()
            .map(|span| self.compiler.ide_doc_site(span))
            .collect::<Vec<_>>()
            .into_iter()
            .filter_map(|span| self.location(span))
            .collect();

        Some(HoverFacts {
            start: span.start as usize,
            end: span.end as usize,
            text: hover.text,
            layout: hover.layout,
            decls,
        })
    }

    /// The declarations `names` (`print`, `Basic.print`, `Type.field`) name as seen from
    /// `offset` of the file at `path`: where doc comment links lead. Falls back to the file's
    /// own scope when the file has no recorded scopes.
    pub(crate) fn resolve_names(
        &mut self,
        path: &Path,
        offset: usize,
        names: &[String],
    ) -> Vec<Decl> {
        let Some((file, at)) = self.at(path, offset) else {
            return Vec::new();
        };
        let Some(scope) = self.compiler.ide_scope_at(file, at) else {
            return Vec::new();
        };
        let names: Vec<Sym> = names.iter().map(|n| Sym::intern(n)).collect();

        self.compiler
            .ide_resolve_path(scope, &names)
            .into_iter()
            .filter_map(|span| self.location(span))
            .collect()
    }

    /// The text of the file at `path` this analysis answers for: the one it compiled, with the
    /// bodies replaced since.
    pub(crate) fn text(&self, path: &Path) -> Option<&str> {
        let file = self.file(path)?;

        match self.edits.of(file) {
            Some(edits) => Some(&*edits.text),
            None => Some(&*self.compiler.src.sources.try_get(file)?.text),
        }
    }

    /// Moves the declarations of `names` in the file at `path` from the text this analysis
    /// answers for to where they are in `text`, the document as it is now.
    pub(crate) fn shift_to(&self, path: &Path, text: &str, names: &mut [IdeName]) {
        let Some(file) = self.file(path) else {
            return;
        };
        let Some(old) = self.text(path) else {
            return;
        };
        let shift = super::DocMap::between(old.as_bytes(), text.as_bytes());

        for name in names.iter_mut() {
            for span in std::iter::once(&mut name.decl).chain(name.docs.as_mut()) {
                if span.file == file {
                    span.start = shift
                        .to_doc_or_same(span.start as usize, crate::semantic::Bias::After)
                        as u32;
                    span.end = shift.to_doc_or_same(span.end as usize, crate::semantic::Bias::After)
                        as u32;
                }
            }
        }
    }

    /// Notes, on each of `names` that is an alias with no docs of its own, the declaration it
    /// names, where its docs are written.
    pub(crate) fn forward_docs(&mut self, names: &mut [IdeName]) {
        for name in names {
            let site = self.compiler.ide_doc_site(name.decl);

            name.docs = (site != name.decl).then_some(site);
        }
    }

    /// The path of each file `names` are declared in, by file number.
    pub(crate) fn decl_files(&self, names: &[IdeName]) -> BTreeMap<u32, String> {
        let mut out = BTreeMap::new();

        for name in names {
            for file in std::iter::once(name.decl.file).chain(name.docs.map(|d| d.file)) {
                if let std::collections::btree_map::Entry::Vacant(slot) = out.entry(file.0)
                    && let Some(source) = self.compiler.src.sources.try_get(file)
                {
                    slot.insert(source.path.to_string());
                }
            }
        }

        out
    }

    /// Declarations the identifier at `offset` names, or the compile-time code that read the
    /// note there, as (path, text, start, end) with byte offsets into that file's text (which
    /// may be a module or stdlib file, not an open document).
    ///
    /// A name bound to another declaration (`half :: half_fast;`) is declared by that binding;
    /// `through_aliases` goes on to the procedures behind it.
    pub(crate) fn definition(
        &mut self,
        path: &Path,
        offset: usize,
        through_aliases: bool,
    ) -> Vec<Decl> {
        let Some((file, at)) = self.at(path, offset) else {
            return Vec::new();
        };
        let spans = if through_aliases {
            self.compiler.ide_procedure_definition(file, at)
        } else {
            self.compiler.ide_definition(file, at)
        };
        let mut found: Vec<Decl> = spans
            .into_iter()
            .filter_map(|span| self.location(span))
            .collect();

        // A note leads to the compile-time code that read it, in whichever program that ran.
        found.extend(
            self.compiler
                .ide_note_readers_at(file, at)
                .into_iter()
                .map(|r| (r.path, r.text, r.offset as usize, r.offset as usize)),
        );
        found
    }

    /// Whether bodies were replaced in this compile since its last full check: what the
    /// compile-time code it would make reads is then missing (a finished compile runs none).
    pub(crate) fn has_replaced_bodies(&self) -> bool {
        !self.edits.is_empty() || self.others.iter().any(|p| !p.edits.is_empty())
    }

    /// The procedures the scope at `offset` gives the bare name written there, by an ordinary
    /// scope lookup that does not use the compile's recorded references: an independent answer
    /// to compare `definition` with. `None` when the position is not a plain name the compile
    /// resolved to a declaration (a member, a module's name, a built-in, a qualified name).
    /// Empty when the name is not a procedure.
    pub(crate) fn scope_procedures(&mut self, path: &Path, offset: usize) -> Option<Vec<Decl>> {
        let (file, at) = self.at(path, offset)?;
        let text = self.text(path)?.to_string();
        let bytes = text.as_bytes();
        let word = |b: u8| b == b'_' || b.is_ascii_alphanumeric();

        if !bytes.get(offset).copied().is_some_and(word) {
            return None;
        }

        let start = (0..=offset).rev().take_while(|&i| word(bytes[i])).last()?;
        let end = (offset..bytes.len())
            .take_while(|&i| word(bytes[i]))
            .last()?
            + 1;
        // A qualified name (`a.b`, `Module.name`) is not a scope lookup.
        let before = bytes[..start]
            .iter()
            .rposition(|b| !b.is_ascii_whitespace());

        if before.is_some_and(|i| bytes[i] == b'.') {
            return None;
        }

        let facts = self.compiler.ed.facts()?;
        let recorded = facts.refs_at(file, at);
        let declared = !recorded.is_empty()
            && recorded.iter().all(|r| {
                !r.decl
                    && matches!(
                        r.what,
                        jaic::ide::IdeWhat::Entity(_)
                            | jaic::ide::IdeWhat::Procs(_)
                            | jaic::ide::IdeWhat::Type(_)
                    )
            });

        if !declared || self.compiler.ide_builtin_reference(file, at) {
            return None;
        }

        let scope = self.compiler.ide_scope_at(file, at)?;
        let name = jaic::intern::Sym::intern(&text[start..end]);
        let spans = self.compiler.ide_scope_procs(scope, name);

        Some(
            spans
                .into_iter()
                .filter_map(|span| self.location(span))
                .collect(),
        )
    }

    /// The members of the enum an inferred `.NAME` at `offset` is expected to be.
    pub(crate) fn complete_inferred(&mut self, path: &Path, offset: usize) -> Option<Vec<IdeName>> {
        let (file, at) = self.at(path, offset)?;
        let mut names = self.compiler.ide_inferred_members(file, at);

        self.names_to_doc(&mut names);
        Some(names)
    }

    /// The fields of the struct literal whose field name starts at `offset`.
    pub(crate) fn complete_literal_fields(
        &mut self,
        path: &Path,
        offset: usize,
    ) -> Option<Vec<IdeName>> {
        let (file, at) = self.at(path, offset)?;
        let mut names = self.compiler.ide_literal_fields(file, at);

        self.names_to_doc(&mut names);
        Some(names)
    }

    /// Of the first `cap` names visible at `offset` that `keep` accepts, those whose type fits
    /// the one the placeholder `.NAME` at `offset + 1` was expected to have; `None` when that
    /// is not known.
    pub(crate) fn complete_fitting(
        &mut self,
        path: &Path,
        offset: usize,
        keep: &dyn Fn(&str) -> bool,
        cap: usize,
    ) -> Option<BTreeSet<String>> {
        let (file, at) = self.at(path, offset)?;
        let scope = self.compiler.ide_scope_at(file, at)?;
        let fitting = self
            .compiler
            .ide_fitting_names(scope, file, at, keep, cap)?;

        Some(fitting.into_iter().collect())
    }

    /// The members of the value whose member name starts at `offset`, by the type the compile
    /// recorded for it.
    pub(crate) fn complete_recorded(&mut self, path: &Path, offset: usize) -> Option<Vec<IdeName>> {
        let (file, at) = self.at(path, offset)?;
        let mut names = self.compiler.ide_recorded_members(file, at)?;

        self.names_to_doc(&mut names);
        Some(names)
    }

    /// The first `cap` names visible at `offset` that `keep` accepts.
    pub(crate) fn visible(
        &mut self,
        path: &Path,
        offset: usize,
        keep: &dyn Fn(&str) -> bool,
        cap: usize,
    ) -> Option<Vec<IdeName>> {
        let (file, at) = self.at(path, offset)?;
        let scope = self.compiler.ide_scope_at(file, at)?;
        let mut names = self
            .compiler
            .ide_visible_matching(scope, file, at, keep, cap);

        self.names_to_doc(&mut names);
        Some(names)
    }

    /// Completion candidates at `offset`, members of `chain` when it is not empty.
    pub(crate) fn complete(
        &mut self,
        path: &Path,
        offset: usize,
        chain: &[&str],
    ) -> Option<Vec<IdeName>> {
        let (file, at) = self.at(path, offset)?;
        let scope = self.compiler.ide_scope_at(file, at)?;

        if chain.is_empty() {
            let mut names = self.compiler.ide_visible(scope, file, at);

            self.names_to_doc(&mut names);

            return Some(names);
        }

        let names: Vec<Sym> = chain.iter().map(|n| Sym::intern(n)).collect();
        // A polymorphic body is checked once per instance, and the receiver is a different type
        // in each (`a.text` where `T` is `Numeric`, `a.count` where it is a string): offer the
        // members of all of them.
        let mut scopes = self.compiler.ide_innermost_scopes_at(file, at);

        if !scopes.contains(&scope) {
            scopes.insert(0, scope);
        }

        let mut receivers: Vec<jaic::ide::IdeReceiver> = Vec::new();

        // The constraint's members lead (`$T/interface I`); the instances' own follow, for the
        // members a body uses that `I` does not declare.
        for viewed in [true, false] {
            for &scope in &scopes {
                let found = if viewed {
                    self.compiler
                        .ide_receiver_at(scope, Some((file, at)), &names)
                } else {
                    self.compiler
                        .ide_instance_receiver_at(scope, Some((file, at)), &names)
                };

                if let Some(receiver) = found
                    && !receivers.contains(&receiver)
                {
                    receivers.push(receiver);
                }
            }
        }

        if receivers.is_empty() {
            return None;
        }

        let mut members = self.compiler.ide_merged_members(&receivers);

        self.names_to_doc(&mut members);
        Some(members)
    }
}

/// `ranges` in source order without those another contains.
fn outermost(mut ranges: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    ranges.sort_unstable_by_key(|&(start, end)| (start, std::cmp::Reverse(end)));
    let mut kept: Vec<(usize, usize)> = Vec::new();

    for range in ranges {
        if kept.last().is_none_or(|last| range.1 > last.1) {
            kept.push(range);
        }
    }

    kept
}
