//! jailint's findings as diagnostics, and its fixes as code actions.
//!
//! Lints come from the same type-checked compile that hover, inlay hints and code lenses use
//! (`semantic::Cache`, keyed by the open texts), so an edit costs one compile however many
//! features ask. A document is linted only when it parses. Its settings come from the nearest
//! `jacket.toml` above it: an open one (the client sent it with `didOpen`, which is how the
//! browser build gets one), else one on disk.
//!
//! Each machine-applicable fix is a preferred `quickfix` on its finding, carrying the finding
//! as its diagnostic and the rule as `data.rule`. `source.fixAll.jailint` applies all of them
//! that do not overlap, as `jailint --fix` would.
use std::path::Path;

use jailint::Lint;
use jailint::config::{Config, Level};

use crate::document::DocumentUri;
use crate::model::{CodeAction, Diagnostic, DiagnosticCode, DiagnosticSeverity, TextEdit};
use crate::position::Range;
use crate::session::{Session, Unchecked};

/// The kind of the action that applies every safe fix in a document.
pub const FIX_ALL_KIND: &str = "source.fixAll.jailint";

/// A settings file (`jacket.toml`) rather than a Jai document.
pub(crate) fn is_config(uri: &DocumentUri) -> bool {
    jacket_config::is_config_file(Path::new(uri.path()))
}

/// What a code action request asks for, from its `context`.
#[derive(Clone, Debug, Default)]
pub struct ActionContext {
    /// Only actions of these kinds (or their sub-kinds); `None` for all.
    pub only: Option<Vec<String>>,
    /// Diagnostics the client shows at the request, jailint's and jaic's: `(code, range)` (a
    /// lint's code is its rule).
    pub diagnostics: Vec<(String, Range)>,
}

impl ActionContext {
    /// An action of `kind` was asked for.
    pub fn wants(&self, kind: &str) -> bool {
        self.only.as_ref().is_none_or(|only| {
            only.iter().any(|k| {
                kind == k
                    || kind
                        .strip_prefix(k.as_str())
                        .is_some_and(|r| r.starts_with('.'))
            })
        })
    }
}

impl Session {
    /// `found` as the `[lint]` levels of the document at `path` leave the findings of the rules
    /// `jaic` owns (`deprecated_use`, `unreachable_statements`): an allowed one is dropped and a
    /// denied one is an error, as `jaic` itself reports it.
    pub(crate) fn apply_rule_levels(&self, path: &Path, found: Vec<Diagnostic>) -> Vec<Diagnostic> {
        let config = self.lint_config(path);

        found
            .into_iter()
            .filter_map(|mut d| {
                let (Some(config), DiagnosticCode::Rule(rule)) = (&config, d.code) else {
                    return Some(d);
                };

                if rule.owner != jaic::lints::Owner::Jaic {
                    return Some(d);
                }

                match config.levels.level(rule, Some(path)) {
                    Level::Allow => None,
                    Level::Deny => {
                        d.severity = DiagnosticSeverity::Error;
                        Some(d)
                    }
                    Level::Warn => Some(d),
                }
            })
            .collect()
    }

    /// Settings for the document at `path`: the nearest `jacket.toml` (open, else on disk), or
    /// the defaults when there is none; `None` when it excludes the document, or when the file
    /// is broken (its problems are its own diagnostics).
    pub(crate) fn lint_config(&self, path: &Path) -> Option<Config> {
        self.lint_config_shared(path)
            .map(|config| (*config).clone())
    }

    /// `lint_config`, shared: the settings of a folder are made once, until a settings file may
    /// have changed (`Index::config_changed`).
    pub(crate) fn lint_config_shared(&self, path: &Path) -> Option<std::rc::Rc<Config>> {
        let folder = path.parent()?;
        let epoch = self.index.borrow().config_epoch;
        let known = {
            let mut memo = self.lint_settings.borrow_mut();

            if memo.0 != epoch {
                *memo = (epoch, jaic::fxhash::HashMap::default());
            }

            memo.1.get(folder).cloned()
        };
        let found = known.unwrap_or_else(|| {
            let made = self
                .find_lint_config(path)
                .map(|found| std::rc::Rc::new(found.unwrap_or_default()));

            self.lint_settings
                .borrow_mut()
                .1
                .insert(folder.to_path_buf(), made.clone());
            made
        });
        let config = found.ok()?;

        (!config.excluded(path)).then_some(config)
    }

    fn find_lint_config(&self, path: &Path) -> Result<Option<Config>, crate::config::Broken> {
        let Some(start) = path.parent() else {
            return Ok(None);
        };
        let mut index = self.index.borrow_mut();
        let loaded = crate::config::load(&crate::config::SessionFiles(self), &mut index, start)?;

        // `load` checked `[lint]`: it holds nothing invalid.
        Ok(loaded.and_then(|loaded| Config::from_lint(&loaded.config.lint, loaded.dir()).ok()))
    }

    /// Whether the `jacket.toml` that applies to the document at `path` is broken.
    pub(crate) fn config_broken(&self, path: &Path) -> bool {
        let Some(start) = path.parent() else {
            return false;
        };
        let mut index = self.index.borrow_mut();

        crate::config::is_broken(&crate::config::SessionFiles(self), &mut index, start)
    }

    /// Lints of the open document `uri`, from the cached compile of its program: `None` while
    /// they cannot be known yet (the compile or the lints are on a worker, or were stopped).
    pub(crate) fn lints(&self, uri: &DocumentUri) -> Option<Vec<Lint>> {
        let Ok(doc) = self.document(uri) else {
            return Some(Vec::new());
        };

        let Some(config) = self.lint_config(Path::new(uri.path())) else {
            return Some(Vec::new());
        };
        // The open documents under the same settings are linted in one pass with this one:
        // the program's lifetime summaries are then built once, not once per document.
        let together: Vec<std::path::PathBuf> = self
            .documents
            .iter()
            .filter(|(_, d)| crate::semantic::parse_error_keyed(&d.text, d.key).is_none())
            .map(|(u, _)| Path::new(u.path()))
            .filter(|p| {
                self.lint_config_shared(p)
                    .is_some_and(|c| c.root == config.root)
            })
            .map(Path::to_path_buf)
            .collect();
        let group = [(config, together)];

        // The lints are made where the compile was (on a worker when there are workers), then
        // read from the kept compile. What asks waits for them: it does not take the compile
        // back from its lints, as a request would (`semantic::Cache::set_answering`).
        let answering = self.set_answering(false);
        let lints = (|| {
            let Some(key) = known(self.run_semantic(uri, &doc.text, |a, _| Some(a.key())))? else {
                return Some(Vec::new());
            };

            // A document that does not parse has no lints, but its program's library bodies are
            // checked as for any other (`Analysis::warm_lints`).
            if !self.semantic.borrow_mut().warm_lints(key, &group) {
                return None;
            }

            if crate::semantic::parse_error_keyed(&doc.text, doc.key).is_some() {
                return Some(Vec::new());
            }

            let lints = self.run_semantic(uri, &doc.text, |analysis, path| {
                analysis.lints(path, &group[0].0)
            });

            known(lints).map(Option::unwrap_or_default)
        })();

        self.set_answering(answering);
        lints
    }

    fn lint_diagnostic(&self, uri: &DocumentUri, l: &Lint) -> Option<Diagnostic> {
        let range = self.range_of(uri, crate::analysis::Span::new(l.start, l.end))?;
        Some(self.lint_diagnostic_at(l, range))
    }

    pub(crate) fn lint_diagnostic_at(&self, l: &Lint, range: crate::Range) -> Diagnostic {
        let mut message = l.message.clone();

        if let Some(help) = &l.help {
            message = format!("{message}\n{help}");
        }

        Diagnostic {
            compiler_code: None,
            range,
            severity: match l.level {
                Level::Deny => DiagnosticSeverity::Error,
                _ => DiagnosticSeverity::Warning,
            },
            code: DiagnosticCode::rule(l.rule),
            message,
            related: l
                .secondary
                .iter()
                .filter_map(|label| {
                    let at = self.location_in(&label.path, &label.text, label.start, label.end)?;

                    Some(crate::model::RelatedInformation {
                        uri: at.uri,
                        range: at.range,
                        message: label.message.clone(),
                    })
                })
                .collect(),
        }
    }

    /// Drop the lints found and published so far: their settings changed.
    pub(crate) fn forget_lints(&self) {
        self.semantic.borrow_mut().forget_lints();
        self.published_lints.borrow_mut().clear();
        self.forget_workspace_lints();
    }

    /// The lints of `uri` as diagnostics (the rule is the code, `jailint` the source),
    /// remembered with the text they are for, so the publication of the
    /// next edit's compile can show them until its own lints are found (`carried_lints`).
    /// Nothing is remembered of a pass that was stopped.
    pub(crate) fn published_lint_diagnostics(&self, uri: &DocumentUri) -> Option<Vec<Diagnostic>> {
        let lints = self.lints(uri)?;

        if let Ok((key, doc)) = self.document_entry(uri)
            && !jaic::interrupt::fired()
        {
            let found = (doc.text.clone(), lints.clone());

            self.published_lints.borrow_mut().insert(key.clone(), found);
        }

        let mut diagnostics: Vec<Diagnostic> = lints
            .iter()
            .filter_map(|l| self.lint_diagnostic(uri, l))
            .collect();

        diagnostics.extend(self.run_path_diagnostics(uri));
        Some(diagnostics)
    }

    /// An Information diagnostic on each call of `uri` that is on the way from a `#run` to a
    /// call some machine cannot make (`unportable_run`), linked to the warning on the `#run`.
    /// Only in the project's own files.
    fn run_path_diagnostics(&self, uri: &DocumentUri) -> Vec<Diagnostic> {
        let path = Path::new(uri.path());
        let Some(config) = self.lint_config(path) else {
            return Vec::new();
        };
        let Ok(doc) = self.document(uri) else {
            return Vec::new();
        };
        let outside = !path.starts_with(&config.root)
            || jaic::sema::Options::host()
                .stdlib_root()
                .is_some_and(|stdlib| path.starts_with(stdlib) && !config.root.starts_with(stdlib));

        if outside {
            return Vec::new();
        }

        let found = self.run_semantic(uri, &doc.text, |analysis, _| {
            Some(analysis.unportable_runs(&config))
        });
        let mut out: Vec<Diagnostic> = Vec::new();

        for jailint::RunLint {
            lint,
            text,
            ..
        } in known(found).flatten().unwrap_or_default()
        {
            let warning = self.location_in(&lint.path, &text, lint.start, lint.end);

            for label in &lint.secondary {
                let Some(at) = self.location_in(&label.path, &label.text, label.start, label.end)
                else {
                    continue;
                };

                if at.uri != uri.as_str() || out.iter().any(|d| d.range == at.range) {
                    continue;
                }

                out.push(Diagnostic {
                    compiler_code: None,
                    range: at.range,
                    severity: DiagnosticSeverity::Information,
                    code: DiagnosticCode::rule(lint.rule),
                    message: format!("on the way from a `#run`: {}", label.message),
                    related: warning
                        .iter()
                        .map(|w| crate::model::RelatedInformation {
                            uri: w.uri.clone(),
                            range: w.range,
                            message: lint.message.clone(),
                        })
                        .collect(),
                });
            }
        }

        out
    }

    /// The findings of the rules `jaic` owns in the text of `uri` now, as soon as its compile is
    /// in: they read only what the compile recorded. The lints published for the text before
    /// the edit stand in for the rest, moved to where they are now; they are kept for the
    /// code actions as the lints that were shown. With no compile to read, the carried lints
    /// stand in for these too.
    pub(crate) fn compile_stage_lints(&self, uri: &DocumentUri) -> Vec<Diagnostic> {
        let mut lints = self.carried(uri);

        if let Some(fresh) = self.meaning_lints(uri) {
            let doc = self.document(uri).ok();
            // The name a stale suppression names is the text it covers.
            let stale_jailint_name = |l: &Lint| {
                doc.as_ref().is_some_and(|doc| {
                    doc.text
                        .get(l.start..l.end)
                        .is_some_and(names_a_rule_jailint_owns)
                })
            };

            // A stale name of a rule `jailint` owns can only be judged with that rule's
            // findings, which the lint pass makes: the last one stands until then.
            lints.retain(|l| {
                !jaic::meaning::rules::RULES.iter().any(|r| r.name == l.rule)
                    || (l.rule == "unused_suppression" && stale_jailint_name(l))
            });
            lints.extend(fresh);

            if let Ok((key, doc)) = self.document_entry(uri)
                && !jaic::interrupt::fired()
            {
                let found = (doc.text.clone(), lints.clone());

                self.published_lints.borrow_mut().insert(key.clone(), found);
            }
        }

        lints
            .iter()
            .filter_map(|l| self.lint_diagnostic(uri, l))
            .collect()
    }

    /// The findings of the rules `jaic` owns in `uri`, `None` while its compile is not in.
    fn meaning_lints(&self, uri: &DocumentUri) -> Option<Vec<Lint>> {
        let doc = self.document(uri).ok()?;
        let config = self.lint_config(Path::new(uri.path()))?;

        if crate::semantic::parse_error(&doc.text).is_some() {
            return None;
        }

        let answering = self.set_answering(false);
        let found = (|| {
            let (key, declarations) = known(self.run_semantic(uri, &doc.text, |analysis, _| {
                Some((analysis.key(), analysis.declarations_edited()))
            }))??;

            // The rules read the file's tree and text whole, so the bodies an edit replaced move
            // into the file first, as for the lint pass (`Session::lints`). A replaced declaration
            // is left as it is: the lint pass settles it, and the next edit of declarations
            // replaces it from the compile as the edit left it.
            if declarations || !self.semantic.borrow_mut().settle(key) {
                return None;
            }

            known(self.run_semantic(uri, &doc.text, |analysis, path| {
                analysis.meaning_lints(path, &config)
            }))
            .flatten()
        })();

        self.set_answering(answering);
        found
    }

    /// The lints last published for `uri`, moved to where they are in its text now. A lint an
    /// edit touched since is left out: the lints of the text now will say whether it stays.
    pub(crate) fn carried_lints(&self, uri: &DocumentUri) -> Vec<Diagnostic> {
        self.carried(uri)
            .iter()
            .filter_map(|l| self.lint_diagnostic(uri, l))
            .collect()
    }

    /// [`Session::carried_lints`] as lints. A fix an edit touched since is left out.
    fn carried(&self, uri: &DocumentUri) -> Vec<jailint::Lint> {
        let Ok((key, doc)) = self.document_entry(uri) else {
            return Vec::new();
        };
        let published = self.published_lints.borrow();
        let Some((text, lints)) = published.get(key) else {
            return Vec::new();
        };
        let shift = crate::semantic::DocMap::between(text.as_bytes(), doc.text.as_bytes());
        let now = doc.text.clone();
        let moved = |label: &mut jailint::SecondaryLabel| {
            if label.path != uri.path() {
                return Some(());
            }

            (label.start, label.end) = shift.range_to_doc(label.start, label.end)?;
            label.text = now.clone();
            Some(())
        };

        lints
            .iter()
            .filter_map(|l| {
                let mut l = l.clone();

                (l.start, l.end) = shift.range_to_doc(l.start, l.end)?;

                for label in &mut l.secondary {
                    moved(label)?;
                }

                let moved_fix = |mut fix: jailint::Fix| {
                    for edit in &mut fix.edits {
                        (edit.start, edit.end) = shift.range_to_doc(edit.start, edit.end)?;
                    }

                    Some(fix)
                };

                l.fix = l.fix.take().and_then(moved_fix);
                // An alternative an edit touched since is left out, like a fix.
                l.alternatives = std::mem::take(&mut l.alternatives)
                    .into_iter()
                    .filter_map(moved_fix)
                    .collect();
                Some(l)
            })
            .collect()
    }

    fn edits(&self, uri: &DocumentUri, fix: &jailint::Fix) -> Option<Vec<TextEdit>> {
        fix.edits
            .iter()
            .map(|e| {
                Some(TextEdit {
                    range: self.range_of(uri, crate::analysis::Span::new(e.start, e.end))?,
                    new_text: e.text.clone(),
                })
            })
            .collect()
    }

    /// Fixes of the lints of `uri` that touch `start..end` (byte offsets) or that the client
    /// named in `context`, and the action that applies every safe fix.
    pub(crate) fn lint_actions(
        &self,
        uri: &DocumentUri,
        start: usize,
        end: usize,
        context: &ActionContext,
    ) -> Vec<CodeAction> {
        // A request for the source action by name (actions on save, the command) is the one
        // that waits for the lints and may compile: with no kept compile of this text the lints
        // would be empty, and the action would be missing although the client shows the
        // findings it fixes. The compile is kept for the next request. The lightbulb (no
        // `only`) answers at once from the lints the client shows, moved to the text now; it is
        // asked again when they change.
        let lints = if context.only.is_some() && context.wants(FIX_ALL_KIND) {
            let _background = self.background();

            self.lints(uri).unwrap_or_default()
        } else {
            self.carried(uri)
        };
        let mut actions = Vec::new();

        if context.wants("quickfix") {
            for l in &lints {
                if l.fix.is_none() && l.alternatives.is_empty() {
                    continue;
                }

                let Some(diagnostic) = self.lint_diagnostic(uri, l) else {
                    continue;
                };
                let named = context
                    .diagnostics
                    .iter()
                    .any(|(rule, range)| rule == l.rule && *range == diagnostic.range);

                if !named && (l.start > end || start > l.end) {
                    continue;
                }

                for fix in l.fix.iter().chain(&l.alternatives) {
                    let Some(edits) = self.edits(uri, fix) else {
                        continue;
                    };

                    actions.push(CodeAction {
                        title: sentence(&fix.title),
                        kind: Some("quickfix"),
                        edit: Some((uri.as_str().into(), edits)),
                        diagnostics: vec![diagnostic.clone()],
                        is_preferred: fix.machine_applicable,
                        rule: Some(l.rule),
                        ..CodeAction::default()
                    });
                }
            }
        }

        if context.wants(FIX_ALL_KIND)
            && let Some(all) = self.fix_all(uri, &lints)
        {
            actions.push(all);
        }

        actions
    }

    /// Every machine-applicable fix of `lints` that does not overlap an earlier one, as one
    /// edit (the same choice `jailint --fix` makes).
    fn fix_all(&self, uri: &DocumentUri, lints: &[Lint]) -> Option<CodeAction> {
        let safe: Vec<&Lint> = lints
            .iter()
            .filter(|l| l.fix.as_ref().is_some_and(|f| f.machine_applicable))
            .collect();
        let chosen = jailint::fix::choose(&safe);
        let mut edits = Vec::new();
        let mut diagnostics = Vec::new();

        for l in chosen {
            let fix = l.fix.as_ref()?;

            edits.extend(self.edits(uri, fix)?);
            diagnostics.extend(self.lint_diagnostic(uri, l));
        }

        if edits.is_empty() {
            return None;
        }

        let n = diagnostics.len();

        Some(CodeAction {
            title: if n == 1 {
                "Fix 1 lint problem".into()
            } else {
                format!("Fix {n} lint problems")
            },
            kind: Some(FIX_ALL_KIND),
            edit: Some((uri.as_str().into(), edits)),
            diagnostics,
            ..CodeAction::default()
        })
    }
}

/// `remove the unused variable` → `Remove the unused variable`.
fn sentence(title: &str) -> String {
    let mut chars = title.chars();

    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// What a check answered, `None` while it cannot be known yet.
fn known<T>(answer: Result<Option<T>, Unchecked>) -> Option<Option<T>> {
    answer.ok()
}

/// `name`, the text a stale suppression covers, is a rule `jailint` owns, a category or `all`:
/// only a pass over every rule can judge those.
fn names_a_rule_jailint_owns(name: &str) -> bool {
    jaic::lints::resolve(name).is_none_or(|rule| rule.owner != jaic::lints::Owner::Jaic)
}
