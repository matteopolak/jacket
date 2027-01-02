//! Opening, changing and closing documents, and their diagnostics.
use std::cell::Ref;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use super::{Document, Session};
use crate::analysis::Span;
use crate::{
    Diagnostic, DiagnosticCode, DiagnosticSeverity, DocumentUri, Error, RelatedInformation,
    TextChange, analysis::Analysis, position::LineIndex,
};

/// A compile diagnostic with where it is (bytes) and what can fix it.
pub(crate) struct Finding {
    pub diagnostic: Diagnostic,
    pub start: usize,
    pub end: usize,
    pub suggestions: Vec<jaic::source::Suggestion>,
}

/// The lexer's and parser's errors of a document, to leave out what the compiler says again at
/// the same place under the same code.
pub(super) struct SyntaxErrors(jaic::fxhash::HashSet<(crate::Position, jaic::diagnostics::Code)>);

impl SyntaxErrors {
    pub(super) fn new(syntax: &[Diagnostic]) -> Self {
        Self(
            syntax
                .iter()
                .filter(|d| matches!(d.code, DiagnosticCode::Lexer | DiagnosticCode::Parser))
                .filter_map(|d| Some((d.range.start, d.compiler_code?)))
                .collect(),
        )
    }

    /// Whether a syntax error of `code` starts at `range`.
    pub(super) fn say(&self, range: &crate::Range, code: jaic::diagnostics::Code) -> bool {
        self.0.contains(&(range.start, code))
    }
}

#[cfg(test)]
mod tests {
    use jaic::diagnostics::Code;

    use super::*;
    use crate::{Position, Range};

    fn at(line: u32) -> Range {
        Range {
            start: Position {
                line,
                character: 2,
            },
            end: Position {
                line,
                character: 6,
            },
        }
    }

    #[test]
    fn a_syntax_error_hides_the_compilers_finding_of_its_code_at_its_start() {
        let syntax = SyntaxErrors::new(&[Diagnostic {
            compiler_code: Some(Code::ParseCaseOutsideSwitch),
            range: at(3),
            severity: DiagnosticSeverity::Error,
            code: DiagnosticCode::Parser,
            message: "expected `;`".into(),
            related: Vec::new(),
        }]);

        assert!(syntax.say(&at(3), Code::ParseCaseOutsideSwitch));
        assert!(!syntax.say(&at(4), Code::ParseCaseOutsideSwitch));
        assert!(!syntax.say(&at(3), Code::TypeMismatch));
        assert!(!syntax.say(&at(3), Code::ParseDeferNeedsStatement));
    }
}

/// How much of a check a publication carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// The compiler's errors and warnings and the unreachable code: what the compile gives.
    Compile,
    /// Everything: the lints and what the other programs of a file find too. Always a superset
    /// of `Compile`, so it replaces it.
    Full,
    /// `Full` as the editor is shown it: a text that does not parse has no lints of its own, so
    /// the lints already shown stay where they are (as in `Compile`) until a text that parses
    /// has its own, rather than all going and being drawn again.
    Live,
}

/// Each open document's diagnostics: its address, version and what to show.
type Publications = Vec<(String, i32, Vec<Diagnostic>)>;

impl Session {
    /// Starts tracking a document with the text the client opened it with.
    ///
    /// Fails when the document is already open, or opening it would pass a limit:
    /// [`documents`](crate::Limits::documents), [`document_bytes`](crate::Limits::document_bytes)
    /// or [`workspace_bytes`](crate::Limits::workspace_bytes).
    pub fn open(&mut self, uri: DocumentUri, version: i32, text: String) -> Result<(), Error> {
        if self.document_uri(&uri).is_some() {
            return Err(Error::AlreadyOpen);
        }

        if self.documents.len() + self.lint_configs.len() >= self.limits.documents {
            return Err(Error::Limit("open document count exceeded"));
        }

        self.admit(&uri, text.len(), 0)?;
        self.patience.reset();
        let unchanged = !crate::lints::is_config(&uri)
            && self
                .environment
                .fs
                .read(Path::new(uri.path()))
                .is_some_and(|bytes| String::from_utf8_lossy(&bytes) == text);

        let path = PathBuf::from(uri.path());

        if crate::lints::is_config(&uri) {
            let on_disk = self.config_on_disk(Path::new(uri.path()));
            let saved = on_disk.clone().unwrap_or_else(|| text.clone());

            self.saved_configs.insert(uri.clone(), saved);
            self.index.borrow_mut().config_changed();

            // Opening the file the settings were already read from changes nothing; a file
            // that is only in the editor (the browser build) brings settings the lints lack.
            if on_disk.is_none() {
                self.forget_lints();
            }
        }

        let text: Arc<str> = Arc::from(text);
        let key = crate::semantic::text_key(&text);
        let index = LineIndex::new(&text);
        let document = if crate::lints::is_config(&uri) {
            Document::new(version, text, key, index)
        } else if self.parses.on_thread() {
            self.parses.opened(&uri, version, text.clone(), key);
            Document::waiting(version, text, key, index)
        } else {
            let parse = super::parsing::parse(&uri, &text, key, None, None, self.limits, false);

            Document::parsed(version, text, key, index, parse)
        };
        let map = if crate::lints::is_config(&uri) {
            &mut self.lint_configs
        } else {
            &mut self.documents
        };

        map.insert(uri, document);

        // After the document is in: what is worked out from the open files is made again.
        if unchanged {
            self.touch();
        } else {
            self.buffer_changed(&path, true);
        }

        self.rebuild();
        Ok(())
    }

    /// Applies the client's changes to an open document, in order. A change with no range
    /// replaces the whole text; `rangeLength` is ignored.
    ///
    /// Fails, leaving the document as it was, when it is not open, `version` is not newer than
    /// the current one, there are more than [`Limits::edits`](crate::Limits::edits) changes, a
    /// range is reversed, or a size limit would be passed.
    pub fn change(
        &mut self,
        uri: &DocumentUri,
        version: i32,
        changes: &[TextChange],
    ) -> Result<(), Error> {
        let key = self.document_uri(uri).ok_or(Error::MissingDocument)?;
        let uri = &key;
        let document = match self.lint_configs.get(uri) {
            Some(config) => config,
            None => self.document(uri)?,
        };

        if version <= document.version {
            return Err(Error::StaleVersion);
        }

        self.patience.reset();
        self.semantic.borrow_mut().edited();

        if changes.len() > self.limits.edits {
            return Err(Error::Limit("incremental edit count exceeded"));
        }

        let old_bytes = document.text.len() + uri.as_str().len();
        let old_text = document.text.clone();
        let mut text = document.text.to_string();

        crate::semantic::copied(text.len());
        let mut index = document.index.clone();

        for change in changes {
            let (start, end) = if let Some(range) = change.range {
                if range.start > range.end {
                    return Err(Error::InvalidEdit("edit range is reversed"));
                }

                let start = index.byte(&text, range.start);
                // `rangeLength` is deprecated and clients count it differently: the range decides.
                (start, index.byte(&text, range.end))
            } else {
                (0, text.len())
            };
            let bytes = text
                .len()
                .checked_sub(end - start)
                .and_then(|n| n.checked_add(change.text.len()))
                .ok_or(Error::Limit("edit size overflow"))?;

            self.admit(uri, bytes, old_bytes)?;
            text.replace_range(start..end, &change.text);
            index.update(&text, start);
        }

        if self.lint_configs.contains_key(uri) {
            let key = crate::semantic::text_key(&text);

            self.lint_configs
                .insert(uri.clone(), Document::new(version, text.into(), key, index));

            return Ok(());
        }

        // A change that leaves the text as it was (an editor reverting to the saved text, say) has
        // nothing to check again. A parse still being made is of the version before, and would be
        // dropped: the text is queued again under this one.
        if *text == *document.text && !document.parsing {
            if let Some(document) = self.documents.get_mut(uri) {
                document.version = version;
            }

            return Ok(());
        }

        // The one copy the text is shared from: the parse, the requests and the compiles hold
        // it, none makes their own.
        crate::semantic::copied(text.len());
        let text: Arc<str> = Arc::from(text);
        let key = crate::semantic::text_key(&text);
        let shape_kept = crate::auto_import::shape_kept(&old_text, &text);
        let document = if self.parses.on_thread() {
            self.parses.edited(uri, version, text.clone(), key);
            Document::waiting(version, text, key, index)
        } else {
            let before = Some((&*document.text, document.lexical_damage.as_slice()));
            let previous = document.syntax_if_made().map(jaic::parser::Syntax::basis);
            let parse = super::parsing::parse(
                uri,
                &text,
                key,
                before,
                previous.as_ref(),
                self.limits,
                false,
            );

            Document::parsed(version, text, key, index, parse)
        };

        self.buffer_edited(Path::new(uri.path()), shape_kept);
        let old = self.documents.insert(uri.clone(), document);

        if let Some(old) = &old {
            jaic::docs::forget(&old.text);
        }

        self.parses.free(old);
        self.rebuild();
        Ok(())
    }

    /// Commit an open settings buffer; ordinary source saves need no additional analysis. Text
    /// the lints were already made under changes nothing.
    pub fn save(&mut self, uri: &DocumentUri) -> Result<(), Error> {
        let key = self.document_uri(uri).ok_or(Error::MissingDocument)?;

        if let Some(config) = self.lint_configs.get(&key) {
            let text = config.text.to_string();

            if self.saved_configs.get(&key) != Some(&text) {
                self.saved_configs.insert(key.clone(), text);
                self.index.borrow_mut().config_changed();
                self.file_changed(Path::new(key.path()), false);
                self.forget_lints();
                self.rebuild();
            }
        }

        Ok(())
    }

    pub(crate) fn config_on_disk(&self, path: &Path) -> Option<String> {
        self.read_config_on_disk(path).ok()
    }

    /// [`Self::config_on_disk`], with the reason a file could not be read.
    pub(crate) fn read_config_on_disk(&self, path: &Path) -> std::io::Result<String> {
        let bytes = self
            .environment
            .fs
            .read(path)
            .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))?;

        String::from_utf8(bytes).map_err(|_| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "stream did not contain valid UTF-8",
            )
        })
    }

    /// Watch notifications describe disk state, never the unfinished editor buffer. An open
    /// settings file whose text on disk is the text already read (the echo of a save, or a late
    /// event for an earlier write) changes nothing.
    pub fn saved_file_changed(&mut self, path: &Path, created_or_deleted: bool) {
        if let Some(uri) = self.open_file_uri(path)
            && self.saved_configs.contains_key(&uri)
        {
            let text = self.config_on_disk(path);

            if text.as_ref() == self.saved_configs.get(&uri) {
                return;
            }

            if let Some(text) = text {
                self.saved_configs.insert(uri, text);
            } else {
                self.saved_configs.remove(&uri);
            }

            self.index.borrow_mut().config_changed();

            self.forget_lints();
        }

        self.file_changed(path, created_or_deleted);
    }

    /// A document's parse is being made on a thread: what reads the documents waits for
    /// `land_parses`.
    pub fn parsing(&self) -> bool {
        self.documents.values().any(|d| d.parsing)
    }

    /// An outline is being made on a thread: a request for one waits for `land_parses`.
    pub fn outlining(&self) -> bool {
        self.parses.outlining()
    }

    /// Takes in the parses the thread made (with `wait`, once all are), then the outlines made
    /// of them; whether any was.
    pub fn land_parses(&mut self, wait: bool) -> bool {
        let mut landed = false;

        for (uri, version, parse) in self.parses.take(wait) {
            let Some(document) = self.documents.get_mut(&uri) else {
                continue;
            };

            // Of an older text, or of the same version of a document closed and opened again.
            if !document.parsing || document.version != version {
                continue;
            }

            match parse {
                Some(parse) if parse.analysis.key == document.key => {
                    document.take(parse);
                }
                Some(_) => continue,
                // The parse panicked: `rebuild` makes it here, where the panic is reported.
                None => document.parsing = false,
            }

            landed = true;
        }

        if landed {
            self.rebuild();
        }

        let outlines = self.parses.take_outlines();

        for (uri, key, text) in &outlines {
            if let Some(document) = self.documents.get(uri)
                && !document.parsing
                && self.analysis_for(uri).is_some_and(|a| a.key == *key)
            {
                let _ = document.symbols.set(text.clone());
            }
        }

        landed || !outlines.is_empty()
    }

    /// Stops tracking a document. Fails when it is not open.
    pub fn close(&mut self, uri: &DocumentUri) -> Result<(), Error> {
        let key = self.document_uri(uri).ok_or(Error::MissingDocument)?;
        let uri = &key;
        let unchanged = self.documents.get(uri).is_some_and(|doc| {
            self.environment
                .fs
                .read(Path::new(uri.path()))
                .is_some_and(|bytes| String::from_utf8_lossy(&bytes) == *doc.text)
        });

        // The document goes first: what is worked out from the open files is made again.
        let config = self.lint_configs.remove(uri).is_some();
        let closed = self.documents.remove(uri);

        if unchanged {
            self.touch();
        } else {
            self.buffer_changed(Path::new(uri.path()), true);
        }

        if config {
            self.index.borrow_mut().config_changed();
            let saved = self.saved_configs.remove(uri);

            // The settings after the close are the file on disk: the same ones the lints were
            // made with when the last save (or the open) read exactly that.
            if saved.is_none() || saved != self.config_on_disk(Path::new(uri.path())) {
                self.forget_lints();
            }

            self.rebuild();

            return Ok(());
        }

        let closed = closed.ok_or(Error::MissingDocument)?;

        self.parses.closed(uri);
        self.parses.free(closed);
        self.call_graphs.borrow_mut().remove(uri);
        self.published_lints.borrow_mut().remove(uri);
        self.rebuild();
        Ok(())
    }

    /// `publications`, unless the transport asked for the check to stop (see
    /// `jaic::interrupt::request`): then `None`, nothing is kept of the partial check, and the
    /// requests that came in are free to run before it starts again.
    pub fn publications_unless_interrupted(&self) -> Option<Vec<(String, i32, Vec<Diagnostic>)>> {
        self.staged_unless_interrupted(Stage::Full)
    }

    /// `publications_unless_interrupted` for one `stage` of the check: the transport publishes
    /// `Stage::Compile` first, then `Stage::Full` once input is quiet.
    pub fn staged_unless_interrupted(
        &self,
        stage: Stage,
    ) -> Option<Vec<(String, i32, Vec<Diagnostic>)>> {
        self.staged(stage).map(|(all, _)| all)
    }

    /// `staged_unless_interrupted`, saying whether every open document is in it: one is left
    /// out while its compile is stopped or on a worker. A stage stopped time after time runs
    /// to its end (see `Patience`).
    pub(crate) fn staged(&self, stage: Stage) -> Option<(Publications, bool)> {
        let patience = match stage {
            Stage::Compile => &self.patience.publication,
            _ => &self.patience.live_lints,
        };
        let (staged, stopped) = patience.run(|| self.publications_at(stage));

        (!stopped).then_some(staged)
    }

    /// The diagnostics of every open document. One whose check did not finish is left out, so
    /// the client keeps what it shows until the next publication.
    pub fn publications(&self) -> Vec<(String, i32, Vec<Diagnostic>)> {
        self.publications_at(Stage::Full).0
    }

    fn publications_at(&self, stage: Stage) -> (Publications, bool) {
        let _background = self.background();
        let configs = self.lint_configs.iter().map(|(uri, doc)| {
            (
                uri.as_str().to_string(),
                doc.version,
                self.manifest_diagnostics(uri),
            )
        });

        let mut complete = true;
        let all = self
            .documents
            .iter()
            .filter_map(|(uri, doc)| {
                let Ok(diagnostics) = self.document_diagnostics(uri, stage) else {
                    complete = false;
                    return None;
                };

                Some((uri.as_str().into(), doc.version, diagnostics))
            })
            .chain(configs)
            .collect();

        (all, complete)
    }

    /// The type checker's errors and warnings, when the program `uri` belongs to fails to
    /// compile (or warns) and the diagnostic (or one of its notes) is in `uri`. Syntax errors
    /// already reported by the syntax layer are deduplicated; independent semantic errors
    /// remain visible. Notes with a place are related information; the rest, and the help,
    /// are appended to the message.
    pub(crate) fn check_diagnostics(&self, uri: &DocumentUri) -> Vec<Diagnostic> {
        self.check_findings(uri)
            .into_iter()
            .map(|f| f.diagnostic)
            .collect()
    }

    /// `check_diagnostics` with the byte range of each and what can fix it.
    pub(crate) fn check_findings(&self, uri: &DocumentUri) -> Vec<Finding> {
        self.try_check_findings(uri).unwrap_or_default()
    }

    /// `check_findings`, or `Error::CheckUnavailable` when the check was stopped, failed or
    /// deferred. A session with nothing to check against has no findings, not an error.
    pub(crate) fn try_check_findings(&self, uri: &DocumentUri) -> Result<Vec<Finding>, Error> {
        let Ok(doc) = self.document(uri) else {
            return Ok(Vec::new());
        };
        let found = match self.run_semantic(uri, &doc.text, |analysis, path| {
            let findings = analysis.check_findings(path);

            self.remember_call_graphs(uri, |path| analysis.made_calls(path));

            analysis.focus(path);
            Some(findings)
        }) {
            Ok(found) => found.unwrap_or_default(),
            Err(_) => return Err(Error::CheckUnavailable),
        };
        let syntax = SyntaxErrors::new(
            &self
                .analysis_for(uri)
                .expect("opened document has analysis")
                .diagnostics,
        );

        Ok(found
            .into_iter()
            .filter_map(|f| {
                let range = self.range_of(uri, Span::new(f.start, f.end))?;

                if syntax.say(&range, f.code) {
                    return None;
                }

                Some(self.check_finding_at(f, range))
            })
            .collect())
    }

    pub(super) fn check_finding_at(
        &self,
        f: crate::semantic::CheckFinding,
        range: crate::Range,
    ) -> Finding {
        let related = f
            .related
            .iter()
            .filter_map(|r| {
                let at = self.location_in(&r.path, &r.text, r.start, r.end)?;

                Some(RelatedInformation {
                    uri: at.uri,
                    range: at.range,
                    message: r.message.clone(),
                })
            })
            .collect();

        Finding {
            diagnostic: Diagnostic {
                compiler_code: None,
                range,
                severity: match f.severity {
                    jaic::diagnostics::Severity::Error => DiagnosticSeverity::Error,
                    jaic::diagnostics::Severity::Warning => DiagnosticSeverity::Warning,
                    jaic::diagnostics::Severity::Note => DiagnosticSeverity::Information,
                },
                code: if f.deprecated {
                    DiagnosticCode::rule("deprecated_use")
                } else {
                    DiagnosticCode::Check
                },
                message: f.display,
                related,
            },
            start: f.start,
            end: f.end,
            suggestions: f.suggestions,
        }
    }

    /// The code of `uri` the compile found can never run, as warnings the editor fades, and the
    /// `#if` arms this target does not compile, as faded hints without a warning.
    pub(crate) fn unreachable_diagnostics(&self, uri: &DocumentUri) -> Vec<Diagnostic> {
        let Ok(doc) = self.document(uri) else {
            return Vec::new();
        };
        let (dead, inactive) = self
            .with_semantic(uri, &doc.text, |analysis, path| {
                Some((analysis.unreachable(path), analysis.inactive(path)))
            })
            .unwrap_or_default();
        let shown = |found: Vec<(usize, usize)>, severity, code, message: &str| {
            found
                .into_iter()
                .filter_map(|(start, end)| {
                    Some(Diagnostic {
                        compiler_code: None,
                        range: self.range_of(uri, Span::new(start, end))?,
                        severity,
                        code,
                        message: message.into(),
                        related: Vec::new(),
                    })
                })
                .collect::<Vec<_>>()
        };
        let mut found = shown(
            dead,
            DiagnosticSeverity::Warning,
            DiagnosticCode::rule("unreachable_statements"),
            "unreachable code",
        );

        found.extend(shown(
            inactive,
            DiagnosticSeverity::Hint,
            DiagnosticCode::Inactive,
            "not compiled for this target",
        ));
        found
    }

    /// Syntax, type and lint diagnostics of `uri` in source order: the diagnostics a pull
    /// answers with. `Error::CheckUnavailable` when the check did not
    /// finish (stopped, failed, or deferred): an empty list would wipe what the client shows.
    pub fn diagnostics(&self, uri: &DocumentUri) -> Result<Vec<Diagnostic>, Error> {
        self.diagnostics_at(uri, Stage::Full)
    }

    /// `diagnostics` for one `stage` of the check: `Stage::Compile` answers once the compile is
    /// in, with the lints of the text before the edit where none touched them.
    pub fn diagnostics_at(
        &self,
        uri: &DocumentUri,
        stage: Stage,
    ) -> Result<Vec<Diagnostic>, Error> {
        if self.config_document(uri).is_some() {
            return Ok(self.manifest_diagnostics(uri));
        }

        if let Some(cached) = self.cached_workspace_diagnostics(uri) {
            return Ok(cached);
        }

        // A pull is a request for the check itself: it is the one request that compiles.
        let _background = self.background();

        self.document(uri)?;
        self.document_diagnostics(uri, stage)
    }

    /// The syntax, type and lint diagnostics of the open document `uri` in source order, for a
    /// pull and for a publication alike.
    fn document_diagnostics(
        &self,
        uri: &DocumentUri,
        stage: Stage,
    ) -> Result<Vec<Diagnostic>, Error> {
        let mut diagnostics = self
            .analysis_for(uri)
            .expect("opened document has analysis")
            .diagnostics
            .clone();

        self.add_semantic_diagnostics(uri, &mut diagnostics, stage)?;
        diagnostics.sort_by_key(|d| (d.range.start.line, d.range.start.character));
        Ok(diagnostics)
    }

    /// What a pull of each open document would answer at `stage`, for the reports that ride
    /// along with another's: one that has a different answer from the file's own pull shows
    /// errors the file does not have. False when a check did not finish.
    pub(crate) fn pull_reports(&self, stage: Stage) -> (Publications, bool) {
        let mut complete = true;
        let manifests = self.lint_configs.iter().map(|(uri, doc)| {
            (
                uri.as_str().to_string(),
                doc.version,
                self.manifest_diagnostics(uri),
            )
        });
        let all = self
            .documents
            .iter()
            .filter_map(|(uri, doc)| {
                if let Ok(diagnostics) = self.diagnostics_at(uri, stage) {
                    Some((uri.as_str().into(), doc.version, diagnostics))
                } else {
                    complete = false;
                    None
                }
            })
            .chain(manifests)
            .collect();

        (all, complete)
    }

    /// The diagnostics of every open document at `stage`; one whose check did not finish is
    /// left out (`publications` for any stage).
    pub fn publications_staged(&self, stage: Stage) -> Vec<(String, i32, Vec<Diagnostic>)> {
        self.publications_at(stage).0
    }

    /// Add to the syntax diagnostics `all` of the open document `uri` what its programs find:
    /// the type checker's errors, the code that never runs, the lints, and what the other
    /// programs it is in find (what the first has found is not added twice). A file in no
    /// program has nothing to be checked against: it keeps its syntax diagnostics and gets
    /// the note that says so.
    fn add_semantic_diagnostics(
        &self,
        uri: &DocumentUri,
        all: &mut Vec<Diagnostic>,
        stage: Stage,
    ) -> Result<(), Error> {
        // What the compile and the lints find depends on the file's settings: none are
        // published while they are broken. Syntax errors do not depend on them.
        if self.config_broken(Path::new(uri.path())) {
            return Ok(());
        }

        // Checked alone, a file that a build claims shows errors it does not have: its check
        // waits for that build.
        if self.awaiting_build(uri) {
            return Err(Error::CheckUnavailable);
        }

        let mut found: Vec<Diagnostic> =
            crate::protocol::phase("compile errors", || self.try_check_findings(uri))?
                .into_iter()
                .map(|f| f.diagnostic)
                .collect();

        found.extend(crate::protocol::phase("unreachable code", || {
            self.unreachable_diagnostics(uri)
        }));
        found = self.apply_rule_levels(Path::new(uri.path()), found);

        if stage == Stage::Compile {
            // Until the lints of this text are found, those of the last text stand in where
            // no edit touched them, so they are not cleared and drawn again on every edit.
            found.extend(crate::protocol::phase("carried lints", || {
                self.compile_stage_lints(uri)
            }));
        } else {
            if stage == Stage::Live
                && self
                    .document(uri)
                    .is_ok_and(|doc| crate::semantic::parse_error(&doc.text).is_some())
            {
                found.extend(self.carried_lints(uri));
            } else {
                // Lints still being made leave the publication incomplete: it is made again
                // once they land.
                found.extend(
                    self.published_lint_diagnostics(uri)
                        .ok_or(Error::CheckUnavailable)?,
                );
            }

            let others = self.sibling_program_diagnostics(uri)?;

            super::workspace_diagnostics::merge(&mut found, &others);
        }

        // After the checks: they run the build metaprograms whose facts say what is reached.
        if self.is_unreached(uri) {
            all.push(super::workspace_diagnostics::not_in_program(
                &self.document(uri)?.text,
            ));
        } else {
            all.extend(found);
        }

        Ok(())
    }

    fn admit(&self, uri: &DocumentUri, bytes: usize, old: usize) -> Result<(), Error> {
        if bytes > self.limits.document_bytes {
            return Err(Error::Limit("document byte budget exceeded"));
        }

        let current = self
            .documents
            .iter()
            .chain(&self.lint_configs)
            .try_fold(0usize, |n, (name, doc)| {
                n.checked_add(name.as_str().len() + doc.text.len())
            })
            .ok_or(Error::Limit("workspace byte overflow"))?;
        let total = current
            .checked_sub(old)
            .and_then(|n| n.checked_add(uri.as_str().len() + bytes))
            .ok_or(Error::Limit("workspace byte overflow"))?;

        if total > self.limits.workspace_bytes {
            return Err(Error::Limit("workspace byte budget exceeded"));
        }

        Ok(())
    }

    pub(crate) fn document(&self, uri: &DocumentUri) -> Result<&Document, Error> {
        self.document_entry(uri).map(|(_, doc)| doc)
    }

    /// Resolve a request spelling to the actual stored key and its current buffer together.
    /// Only the filesystem can establish equivalence between distinct native paths.
    pub(crate) fn document_entry(
        &self,
        uri: &DocumentUri,
    ) -> Result<(&DocumentUri, &Document), Error> {
        let key = self.document_uri(uri).ok_or(Error::MissingDocument)?;

        self.documents
            .get_key_value(&key)
            .ok_or(Error::MissingDocument)
    }

    pub(crate) fn document_uri(&self, uri: &DocumentUri) -> Option<DocumentUri> {
        if self.documents.contains_key(uri) || self.lint_configs.contains_key(uri) {
            return Some(uri.clone());
        }

        self.open_file_uri(Path::new(uri.path()))
    }

    /// The URI to report for `path`: an open document's own spelling when `path` is that file
    /// under another name (a symlinked folder such as macOS `/var` -> `/private/var`), so the
    /// client recognizes the document it opened rather than seeing a second, unopened one.
    pub(crate) fn client_uri(&self, path: &Path) -> Option<DocumentUri> {
        self.open_file_uri(path)
            .or_else(|| DocumentUri::from_path(path).ok())
    }

    pub(crate) fn open_file_uri(&self, path: &Path) -> Option<DocumentUri> {
        if let Ok(uri) = DocumentUri::from_path(path)
            && (self.documents.contains_key(&uri) || self.lint_configs.contains_key(&uri))
        {
            return Some(uri);
        }

        let want = self.key(&self.environment, path);

        self.open_file_identities()
            .iter()
            .find(|(path, _)| *path == want)
            .map(|(_, uri)| uri.clone())
    }

    /// Each open file's key on disk and its URI, worked out once until a file opens or closes.
    pub(crate) fn open_file_identities(&self) -> Ref<'_, [(PathBuf, DocumentUri)]> {
        let env = &self.environment;

        self.open_file_identities
            .borrow_mut()
            .get_or_insert_with(|| {
                self.documents
                    .keys()
                    .chain(self.lint_configs.keys())
                    .map(|uri| (self.key(env, Path::new(uri.path())), uri.clone()))
                    .collect()
            });

        Ref::map(self.open_file_identities.borrow(), |known| {
            known.as_deref().unwrap_or_default()
        })
    }

    pub(crate) fn analysis_for(&self, uri: &DocumentUri) -> Option<&Rc<Analysis>> {
        self.analyses.get(&self.document_uri(uri)?)
    }

    /// The analysis whose declarations stand for `uri`'s: that of its text when it parsed, else
    /// the last one that did, with the text its offsets are in (compare it with the document's
    /// to move them, see `semantic::DocMap`).
    pub(crate) fn declarations(&self, uri: &DocumentUri) -> Option<(&Analysis, &str)> {
        let (key, doc) = self.document_entry(uri).ok()?;
        let current = self.analyses.get(key)?;

        match self.parsed.get(key) {
            Some(parsed) if !current.complete => Some((&parsed.analysis, &parsed.text)),
            _ => Some((current, &doc.text)),
        }
    }
}
