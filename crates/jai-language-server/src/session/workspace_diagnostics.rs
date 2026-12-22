//! Completed workspace diagnostic snapshots, independent of which files the editor opens.
use std::collections::BTreeMap;
use std::hash::{Hash as _, Hasher as _};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use super::Session;
use super::documents::SyntaxErrors;
use crate::analysis::Span;
use crate::semantic::{ClosedSyntax, Reads, text_hash};
use crate::{
    Diagnostic, DiagnosticCode, DiagnosticSeverity, DocumentUri, Error, position::LineIndex,
};

pub(crate) type WorkspaceReport = (String, Option<i32>, Vec<Diagnostic>);

struct FileDiagnostics {
    stamp: u64,
    /// What the compile finds, the syntax's included.
    items: Vec<Diagnostic>,
    /// The syntax of a closed file, which the next snapshot takes again while its text is the
    /// same.
    syntax: Option<Arc<ClosedSyntax>>,
    /// The syntax's own items (`Session::syntax_items`), and the index epoch they were made at:
    /// which loads can be read changes with the files there are.
    syntax_items: Vec<Diagnostic>,
    syntax_epoch: u64,
    /// The lints, kept apart: taken after the rest (`Snapshot::linted`).
    lints: Vec<Diagnostic>,
}

impl FileDiagnostics {
    fn merge_into(&self, all: &mut Vec<Diagnostic>) {
        merge(all, &self.items);
        merge(all, &self.lints);
    }
}

struct Snapshot {
    dependencies: Reads,
    stale: bool,
    /// Its lints are the program's now. A snapshot is first taken without them, so indexing
    /// does not wait for the lints of files nobody has open; until they are made it shows
    /// what the last snapshot of an unchanged file found (`Session::lint_closed_files`).
    linted: bool,
    files: BTreeMap<PathBuf, FileDiagnostics>,
}

#[derive(Default)]
pub(super) struct WorkspaceDiagnostics {
    /// A hash of the reports a client was last handed, none before the first.
    handed: Option<u64>,
    /// A snapshot was stored since, which may say something else.
    replaced: bool,
    active: bool,
    roots: BTreeMap<PathBuf, Snapshot>,
    /// The project files no entry reaches: their syntax and the note that says so.
    unreached: BTreeMap<PathBuf, FileDiagnostics>,
    /// Whether `unreached` is what the programs and files are now.
    unreached_fresh: bool,
    /// The index epoch it was worked out at: what a build records afterwards (an entry's
    /// graph was out of date when it ran) decides it again.
    unreached_epoch: Option<u64>,
}

/// What `reports` show a user: the files with something to say, and what each says.
fn diagnostics_hash(reports: &[WorkspaceReport]) -> u64 {
    let mut hasher = jaic::fxhash::FxHasher::default();

    for (uri, _, items) in reports.iter().filter(|(.., items)| !items.is_empty()) {
        uri.hash(&mut hasher);
        items.hash(&mut hasher);
    }

    hasher.finish()
}

/// The note on a file that is part of no program, as an information on its first line.
pub(super) fn not_in_program(text: &str) -> Diagnostic {
    let end = text.find('\n').unwrap_or(text.len());
    let lines = LineIndex::new(text);

    Diagnostic {
        compiler_code: None,
        range: lines.range(text, Span::new(0, end)).unwrap_or_default(),
        severity: DiagnosticSeverity::Information,
        code: DiagnosticCode::NotInProgram,
        message: "No program entry loads or imports this file, so it is not checked as part \
                  of one: names it takes from other files are unknown to it, and its types \
                  and lints are not checked against the project. To check it, `#load` it from \
                  an entry, list it in `[project] entry` in jacket.toml, or put it in `tests/` \
                  as a test program."
            .into(),
        related: Vec::new(),
    }
}

/// Add `more` to `all`, skipping what a program already reported: a file several programs
/// include (`#load`ed by two entries) shows what any of them finds wrong with it.
pub(super) fn merge(all: &mut Vec<Diagnostic>, more: &[Diagnostic]) {
    let mut seen: jaic::fxhash::HashSet<&Diagnostic> = all.iter().collect();
    let fresh: Vec<Diagnostic> = more
        .iter()
        .filter(|item| seen.insert(item))
        .cloned()
        .collect();

    all.extend(fresh);
}

impl WorkspaceDiagnostics {
    /// The files the snapshot of each program read.
    pub(super) fn files_read(&self) -> Vec<crate::semantic::ProgramReads> {
        self.roots
            .iter()
            .map(|(root, s)| crate::semantic::ProgramReads {
                root: root.clone(),
                files: s
                    .dependencies
                    .content_read()
                    .map(Path::to_path_buf)
                    .collect(),
                dirs: s
                    .dependencies
                    .listed_dirs()
                    .map(Path::to_path_buf)
                    .collect(),
            })
            .collect()
    }

    /// What the text of `path` said each time a snapshot's compile read it.
    pub(super) fn stamps_of<'a>(
        &'a self,
        path: &'a Path,
    ) -> impl Iterator<Item = Option<u64>> + 'a {
        self.roots
            .values()
            .filter(|s| s.dependencies.reads_content(path))
            .map(|s| s.dependencies.stamp_of(path))
    }

    pub(super) fn invalidate(&mut self, path: &Path, topology: bool) {
        let mut reach = false;
        let mut in_program = false;

        for snapshot in self.roots.values_mut() {
            in_program |= snapshot.files.remove(path).is_some();
            let hit = topology && snapshot.dependencies.concerns(path)
                || path.extension().is_some_and(|e| e == "toml")
                || snapshot.dependencies.reads_content(path);

            snapshot.stale |= hit;
            reach |= hit;
        }

        // A file no program holds can be one no program reaches: opening, closing or editing
        // it changes what is said of it.
        let loose = !in_program && path.extension().is_some_and(|e| e == "jai");

        if reach || loose {
            self.unreached_fresh = false;
        }
    }

    /// The lints of every snapshot were made under settings that changed: they are made again,
    /// and until then the open documents are answered by their own check.
    pub(super) fn forget_lints(&mut self) {
        for snapshot in self.roots.values_mut() {
            snapshot.linted = false;
        }
    }

    /// The program `root`'s snapshot is taken again.
    pub(super) fn invalidate_program(&mut self, root: &Path) {
        if let Some(snapshot) = self.roots.get_mut(root) {
            snapshot.stale = true;
        }
    }

    pub(super) fn invalidate_all(&mut self) {
        for snapshot in self.roots.values_mut() {
            snapshot.stale = true;
        }

        self.unreached_fresh = false;
    }

    pub(super) fn clear(&mut self) {
        self.roots.clear();
        self.unreached.clear();
        self.unreached_fresh = false;
    }
}

impl Session {
    /// What the compile in `analysis` finds in `path` (whose text is `text`): the type
    /// checker's errors and warnings and the code that never runs, leaving out the errors the
    /// `syntax` diagnostics already say.
    pub(super) fn semantic_items(
        &self,
        analysis: &mut crate::semantic::Analysis,
        path: &Path,
        text: &str,
        lines: &LineIndex,
        syntax: &[Diagnostic],
    ) -> Vec<Diagnostic> {
        let mut items = Vec::new();

        analysis.focus(path);
        let syntax = SyntaxErrors::new(syntax);

        for finding in analysis.check_findings(path) {
            let Ok(range) = lines.range(text, Span::new(finding.start, finding.end)) else {
                continue;
            };

            if syntax.say(&range, finding.code) {
                continue;
            }

            items.push(self.check_finding_at(finding, range).diagnostic);
        }

        for (start, end) in analysis.unreachable(path) {
            if let Ok(range) = lines.range(text, Span::new(start, end)) {
                items.push(Diagnostic {
                    compiler_code: None,
                    range,
                    severity: DiagnosticSeverity::Warning,
                    code: DiagnosticCode::rule("unreachable_statements"),
                    message: "unreachable code".into(),
                    related: Vec::new(),
                });
            }
        }

        for (start, end) in analysis.inactive(path) {
            if let Ok(range) = lines.range(text, Span::new(start, end)) {
                items.push(Diagnostic {
                    compiler_code: None,
                    range,
                    severity: DiagnosticSeverity::Hint,
                    code: DiagnosticCode::Inactive,
                    message: "not compiled for this target".into(),
                    related: Vec::new(),
                });
            }
        }

        self.apply_rule_levels(path, items)
    }

    /// The lints of `path` (whose text is `text`) in `analysis`. `None` when stopped.
    pub(super) fn lint_items(
        &self,
        analysis: &mut crate::semantic::Analysis,
        path: &Path,
        text: &str,
        lines: &LineIndex,
    ) -> Option<Vec<Diagnostic>> {
        let Some(config) = self.lint_config_shared(path) else {
            return Some(Vec::new());
        };

        analysis.focus(path);
        Some(
            analysis
                .lints(path, &config)?
                .iter()
                .filter_map(|lint| {
                    let range = lines.range(text, Span::new(lint.start, lint.end)).ok()?;

                    Some(self.lint_diagnostic_at(lint, range))
                })
                .collect(),
        )
    }

    /// What the programs of the open document `uri` other than the one requests use report
    /// for it (`sibling_roots`), checked now: the open buffers are what they compile, and an
    /// edit leaves no snapshot to take them from. `CheckUnavailable` when one is stopped.
    pub(crate) fn sibling_program_diagnostics(
        &self,
        uri: &DocumentUri,
    ) -> Result<Vec<Diagnostic>, Error> {
        let Ok(doc) = self.document(uri) else {
            return Ok(Vec::new());
        };
        let env = &self.environment;
        let roots = self.sibling_roots(uri);

        if roots.is_empty() {
            return Ok(Vec::new());
        }

        let (files, ..) = self
            .compile_inputs(uri, &doc.text)
            .ok_or(Error::CheckUnavailable)?;
        let syntax = &self
            .analysis_for(uri)
            .expect("opened document has analysis")
            .diagnostics;
        let lines = LineIndex::new(&doc.text);
        let path = Path::new(uri.path());
        let mut found = Vec::new();

        for root in roots {
            // An untrusted workspace does not run the metaprogram that would build the file.
            if !self.trusted() && self.is_build_metaprogram(&root) {
                continue;
            }

            let dirs = self.import_dirs(&root);
            let mut cache = self.semantic.borrow_mut();
            let analysis = cache
                .analyze(env, &root, &dirs, files.clone())
                .ok_or(Error::CheckUnavailable)?;
            let items = self.semantic_items(analysis, path, &doc.text, &lines, syntax);
            let lints = self
                .lint_items(analysis, path, &doc.text, &lines)
                .ok_or(Error::CheckUnavailable)?;

            self.sync_builds(&cache);
            merge(&mut found, &items);
            merge(&mut found, &lints);
        }

        Ok(found)
    }

    /// Bring the closed files no program reaches up to date: their syntax diagnostics and the
    /// note that says they are not checked as part of a program, open or closed. `true` when that changed.
    fn refresh_unreached(&self) -> bool {
        let env = &self.environment;
        let wanted: Vec<PathBuf> = self.unreached_files().into_iter().collect();
        let mut old = std::mem::take(&mut self.workspace_diagnostics.borrow_mut().unreached);
        let mut now = BTreeMap::new();
        let mut changed = false;
        let touched = self.index.borrow_mut().take_changed_files();

        for path in wanted {
            let Some(uri) = self.client_uri(&path) else {
                continue;
            };

            // A closed file nothing reported changed since is what it was: it is not read again.
            if !touched.contains(&path)
                && self.document(&uri).is_err()
                && old.get(&path).is_some_and(|kept| kept.syntax.is_some())
                && let Some(kept) = old.remove(&path)
            {
                now.insert(path, kept);

                continue;
            }

            // What the editor shows when the file is open, else what is on disk.
            let text = match self.document(&uri) {
                Ok(doc) => doc.text.to_string(),
                Err(_) => match env.fs.read(&path) {
                    Some(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
                    None => continue,
                },
            };
            let stamp = text_hash(text.as_bytes());
            let file = match old.remove(&path) {
                Some(kept) if kept.stamp == stamp => kept,
                _ => {
                    changed = true;
                    let (mut items, syntax) = if let Some(open) = self.analysis_for(&uri) {
                        (open.diagnostics.clone(), None)
                    } else {
                        let syntax = self.closed_file_syntax([], &uri, &text);

                        (
                            self.syntax_items(&syntax, &text, &LineIndex::new(&text)),
                            Some(syntax),
                        )
                    };

                    items.push(not_in_program(&text));
                    FileDiagnostics {
                        stamp,
                        items,
                        syntax,
                        syntax_items: Vec::new(),
                        syntax_epoch: 0,
                        lints: Vec::new(),
                    }
                }
            };

            now.insert(path, file);
        }

        changed |= !old.is_empty();
        let epoch = self.index.borrow().epoch();
        let mut state = self.workspace_diagnostics.borrow_mut();

        state.unreached = now;
        state.replaced |= changed;
        state.unreached_fresh = true;
        state.unreached_epoch = Some(epoch);
        changed
    }

    /// The settings the lints were made under changed (`WorkspaceDiagnostics::forget_lints`).
    pub(crate) fn forget_workspace_lints(&self) {
        self.workspace_diagnostics.borrow_mut().forget_lints();
    }

    /// Start closed-file diagnostics after the LSP client's initialized notification.
    pub fn enable_workspace_diagnostics(&self) {
        self.workspace_diagnostics.borrow_mut().active = true;
    }

    fn diagnostic_entries(&self) -> Option<Vec<PathBuf>> {
        if !self.workspace_diagnostics.borrow().active || !self.trusted() {
            return None;
        }

        let env = &self.environment;
        Some(self.checked_entries(env).iter().cloned().collect())
    }

    pub(super) fn workspace_diagnostics_pending(&self) -> bool {
        let Some(entries) = self.diagnostic_entries() else {
            return false;
        };
        let state = self.workspace_diagnostics.borrow();

        state.roots.keys().any(|root| !entries.contains(root))
            || entries
                .iter()
                .any(|root| state.roots.get(root).is_none_or(|s| s.stale))
            || !state.unreached_fresh
            || state.unreached_epoch != Some(self.index.borrow().epoch())
    }

    /// Check one program's diagnostics as a batch. Interrupted results never replace a
    /// completed snapshot; a client fetches the new snapshot after indexing finishes.
    pub(super) fn index_workspace_diagnostics(&self) -> Option<(usize, usize)> {
        let entries = self.diagnostic_entries()?;
        let removed = {
            let mut state = self.workspace_diagnostics.borrow_mut();
            let old = state.roots.len();

            state.roots.retain(|root, _| entries.contains(root));
            old != state.roots.len()
        };
        let root = entries
            .iter()
            .find(|root| {
                self.workspace_diagnostics
                    .borrow()
                    .roots
                    .get(*root)
                    .is_none_or(|s| s.stale)
            })
            .cloned();
        let Some(root) = root else {
            let counts = (entries.len(), entries.len());

            self.record_diagnostic_counts(counts);
            let unreached = self.refresh_unreached();

            return (removed || unreached).then_some(counts);
        };

        jaic::interrupt::arm();
        self.at_priority(crate::semantic::Priority::Idle, || {
            self.snapshot_program(&root)
        });
        jaic::interrupt::disarm();

        let done = self
            .workspace_diagnostics
            .borrow()
            .roots
            .values()
            .filter(|s| !s.stale)
            .count();

        self.record_diagnostic_counts((done, entries.len()));
        Some((done, entries.len()))
    }

    /// Whether the workspace diagnostics are on and the snapshot of `root` is missing or stale.
    pub(super) fn snapshot_waits(&self, root: &Path) -> bool {
        let state = self.workspace_diagnostics.borrow();

        state.active && self.trusted() && state.roots.get(root).is_none_or(|s| s.stale)
    }

    /// Whether the diagnostics snapshot of the program `root` is to be taken (again).
    pub(super) fn snapshot_due(&self, root: &Path) -> bool {
        self.diagnostic_entries()
            .is_some_and(|entries| entries.iter().any(|e| e == root))
            && self
                .workspace_diagnostics
                .borrow()
                .roots
                .get(root)
                .is_none_or(|s| s.stale)
    }

    /// The buffers of the open documents, as a compile reads them.
    pub(super) fn open_buffers(&self) -> crate::semantic::Buffers {
        Arc::new(
            self.documents
                .iter()
                .map(|(uri, doc)| {
                    (
                        PathBuf::from(uri.path()),
                        Arc::<[u8]>::from(doc.ide_text().as_bytes()),
                    )
                })
                .collect(),
        )
    }

    /// The files of `analysis` in the workspace, with the text it compiled.
    fn workspace_files(
        &self,
        env: &crate::semantic::Environment,
        root: &Path,
        analysis: &crate::semantic::Analysis,
    ) -> Arc<BTreeMap<PathBuf, Arc<str>>> {
        analysis.workspace_sources(&self.workspace_scope(env, root))
    }

    /// The folders whose files of the program `root` the workspace's diagnostics cover.
    fn workspace_scope(&self, env: &crate::semantic::Environment, root: &Path) -> Vec<PathBuf> {
        if self.workspace_folders.is_empty() {
            root.parent().into_iter().map(Path::to_path_buf).collect()
        } else {
            self.workspace_folders
                .iter()
                .map(|dir| jaic::paths::file_identity(&*env.fs, dir))
                .collect()
        }
    }

    /// The syntax of a closed file, `text` read as `uri`: the first of `made` that is of this
    /// text, else built here.
    fn closed_file_syntax<'a>(
        &self,
        made: impl IntoIterator<Item = Option<&'a Arc<ClosedSyntax>>>,
        uri: &DocumentUri,
        text: &str,
    ) -> Arc<ClosedSyntax> {
        made.into_iter()
            .flatten()
            .find(|made| made.is_of(uri, text))
            .cloned()
            .unwrap_or_else(|| Arc::new(ClosedSyntax::build(uri.clone(), text, self.limits)))
    }

    /// The diagnostics of `syntax`, and a warning on each of its loads nothing can read, like
    /// an open file's.
    fn syntax_items(
        &self,
        syntax: &ClosedSyntax,
        text: &str,
        lines: &LineIndex,
    ) -> Vec<Diagnostic> {
        let mut items = syntax.diagnostics.clone();

        items.extend(self.unreadable_loads(&syntax.loads, lines, text));
        items
    }

    /// `paths` in groups that share lint settings, leaving out those not linted.
    fn lint_groups<'a>(
        &self,
        paths: impl IntoIterator<Item = &'a PathBuf>,
    ) -> Vec<(jailint::config::Config, Vec<PathBuf>)> {
        let mut groups: BTreeMap<PathBuf, (jailint::config::Config, Vec<PathBuf>)> =
            BTreeMap::new();

        for path in paths {
            if let Some(config) = self.lint_config_shared(path) {
                groups
                    .entry(config.root.clone())
                    .or_insert_with(|| ((*config).clone(), Vec::new()))
                    .1
                    .push(path.clone());
            }
        }

        groups.into_values().collect()
    }

    /// The text of `path` the editor shows: the open document's, else what was compiled.
    fn shown_text(&self, uri: &DocumentUri, compiled: &Arc<str>) -> Arc<str> {
        self.document(uri)
            .map_or_else(|_| compiled.clone(), |doc| doc.text.clone())
    }

    /// The hash and the line index of `text`, the text of `path`: made again only when the file's
    /// text is another one than last time (not the same `Arc`).
    fn text_facts(&self, path: &Path, text: &Arc<str>) -> (u64, Rc<LineIndex>) {
        let mut known = self.snapshot_texts.borrow_mut();

        if let Some((seen, stamp, lines)) = known.get(path)
            && Arc::ptr_eq(seen, text)
        {
            return (*stamp, lines.clone());
        }

        let stamp = text_hash(text.as_bytes());
        let lines = Rc::new(LineIndex::new(text));

        known.insert(path.to_path_buf(), (text.clone(), stamp, lines.clone()));
        (stamp, lines)
    }

    /// The diagnostics of every workspace file the program `root` holds, none when it is not
    /// compiled or input stops it (see `snapshot_program`).
    fn take_snapshot(&self, root: &Path) -> Option<Snapshot> {
        let _named = jaic::progress::work("collecting diagnostics");
        let env = &self.environment;
        let buffers = self.open_buffers();
        let dirs = self.import_dirs(root);
        let _background = self.background();
        let mut cache = self.semantic.borrow_mut();
        let analysis = cache.analyze(env, root, &dirs, buffers)?;
        let sources = self.workspace_files(env, root, analysis);
        let linted = !analysis.lints_missing(&self.lint_groups(sources.keys()));
        let state = self.workspace_diagnostics.borrow();
        let before = state.roots.get(root).map(|s| &s.files);
        let mut files = BTreeMap::new();

        for (path, compiled_text) in sources.iter() {
            if jaic::interrupt::should_stop() {
                return None;
            }

            let path = path.clone();
            let uri = self.client_uri(&path)?;
            let text = self.shown_text(&uri, compiled_text);
            let (stamp, lines) = self.text_facts(&path, &text);
            let kept = before.and_then(|files| files.get(&path));
            let epoch = self.index.borrow().epoch();
            let (mut items, syntax, own) = if let Some(open) = self.analysis_for(&uri) {
                (open.diagnostics.clone(), None, Vec::new())
            } else {
                match kept {
                    // The syntax of a text the last snapshot read, and what it said of it, are
                    // what they were while no file came or went.
                    Some(file)
                        if file.stamp == stamp
                            && file.syntax.is_some()
                            && file.syntax_epoch == epoch =>
                    {
                        (
                            file.syntax_items.clone(),
                            file.syntax.clone(),
                            file.syntax_items.clone(),
                        )
                    }
                    _ => {
                        let made = [
                            analysis.closed_syntax(&path),
                            kept.and_then(|f| f.syntax.as_ref()),
                        ];
                        let syntax = self.closed_file_syntax(made, &uri, &text);
                        let items = self.syntax_items(&syntax, &text, &lines);

                        (items.clone(), Some(syntax), items)
                    }
                }
            };
            let semantic = self.semantic_items(analysis, &path, &text, &lines, &items);

            items.extend(semantic);

            let lints = if linted {
                self.lint_items(analysis, &path, &text, &lines)?
            } else {
                kept.filter(|file| file.stamp == stamp)
                    .map_or_default(|file| file.lints.clone())
            };

            files.insert(
                path,
                FileDiagnostics {
                    stamp,
                    items,
                    syntax,
                    syntax_items: own,
                    syntax_epoch: epoch,
                    lints,
                },
            );
        }

        let (dependencies, _) = analysis.inputs_read();

        self.sync_builds(&cache);
        Some(Snapshot {
            dependencies,
            stale: false,
            linted,
            files,
        })
    }

    /// Takes the diagnostics of every workspace file the program `root` holds, in the caller's
    /// armed span (see `jaic::interrupt`): whether the snapshot was taken. Stopped by input, or
    /// waiting for the compile on a worker, it is not. Lints come in it only when the compile
    /// has them all already; else `lint_program` adds them later, and until then a file keeps
    /// the lints of its last snapshot if its text is the same.
    pub(super) fn snapshot_program(&self, root: &Path) -> bool {
        let Some(snapshot) = self
            .take_snapshot(root)
            .filter(|_| !jaic::interrupt::fired())
        else {
            return false;
        };
        let mut state = self.workspace_diagnostics.borrow_mut();
        let same_reads = state
            .roots
            .get(root)
            .is_some_and(|before| before.dependencies.same_reads(&snapshot.dependencies));

        state.roots.insert(root.to_path_buf(), snapshot);
        state.replaced = true;

        // What the programs record decides what none of them reaches: a program that reads the
        // files and folders it read before reaches the same ones.
        if !same_reads {
            state.unreached_fresh = false;
        }

        true
    }

    /// Adds the lints of the program `root` to its snapshot, which is fresh, in the caller's
    /// armed span: whether they were added. They are made on a worker with the compile lent
    /// to it, so until it is back they are not.
    pub(super) fn lint_program(&self, root: &Path) -> bool {
        let env = &self.environment;
        let buffers = self.open_buffers();
        let dirs = self.import_dirs(root);
        let _background = self.background();
        let lints = (|| {
            let mut cache = self.semantic.borrow_mut();
            let analysis = cache.analyze(env, root, &dirs, Arc::clone(&buffers))?;
            let sources = self.workspace_files(env, root, analysis);
            let key = analysis.key();

            if !cache.warm_lints(key, &self.lint_groups(sources.keys())) {
                return None;
            }

            let analysis = cache.analyze(env, root, &dirs, buffers)?;
            let mut lints = BTreeMap::new();

            for (path, compiled_text) in sources.iter() {
                let Some(uri) = self.client_uri(path) else {
                    continue;
                };
                let text = self.shown_text(&uri, compiled_text);
                let (_, lines) = self.text_facts(path, &text);

                lints.insert(
                    path.clone(),
                    self.lint_items(analysis, path, &text, &lines)?,
                );
            }

            Some(lints)
        })();
        let Some(mut lints) = lints.filter(|_| !jaic::interrupt::fired()) else {
            return false;
        };
        let mut state = self.workspace_diagnostics.borrow_mut();
        let Some(snapshot) = state.roots.get_mut(root).filter(|s| !s.stale) else {
            return false;
        };

        for (path, file) in &mut snapshot.files {
            file.lints = lints.remove(path).unwrap_or_default();
        }

        snapshot.linted = true;
        state.replaced = true;
        drop(state);
        self.release_indexed(root);
        true
    }

    /// Lets go of the compiles of `root` once its snapshot holds everything indexing wanted of
    /// them, unless an open document belongs to the program: a program nobody has open is not
    /// held in memory, and is compiled again when a file of it is opened.
    fn release_indexed(&self, root: &Path) {
        if !self.holds_open_document(&root.to_path_buf()) {
            self.semantic.borrow_mut().release_idle(root);
        }
    }

    /// The programs whose snapshot is fresh and waits for its lints, but those whose lints
    /// are being made.
    fn unlinted_programs(&self) -> Vec<PathBuf> {
        let Some(entries) = self.diagnostic_entries() else {
            return Vec::new();
        };
        let cache = self.semantic.borrow();

        entries
            .into_iter()
            .filter(|root| {
                self.lints_wait(root) && !cache.spare_lent_for(root, &self.import_dirs(root))
            })
            .collect()
    }

    /// Starts the lints of the closed files of `root`, just indexed, on its kept compile: they
    /// are made while the workers have nothing else to do, so it need not be compiled again
    /// for them. One program at a time, so they hold no more than one compile beyond those
    /// kept; the others' lints come later (`lint_closed_files`). Compiled on this thread, they
    /// are made at once, in a span input stops.
    pub(super) fn lint_beside(&self, root: &Path) {
        let on_workers = self.semantic.borrow().on_workers();

        if !self.lints_wait(root) {
            return;
        }

        if on_workers {
            if self.semantic.borrow().spare_lent() {
                return;
            }

            self.at_priority(crate::semantic::Priority::Spare, || self.lint_program(root));

            return;
        }

        // Compiled on this thread, it is the compile the snapshot was just taken from that is
        // kept; the lints made later would compile the program again.
        jaic::interrupt::arm();
        let linted = self.at_priority(crate::semantic::Priority::Idle, || self.lint_program(root));

        if !jaic::interrupt::disarm() && linted {
            self.linted_inline.borrow_mut().push(root.to_path_buf());
        }
    }

    /// Whether the snapshot of `root` is fresh and waits for its lints.
    fn lints_wait(&self, root: &Path) -> bool {
        self.workspace_diagnostics
            .borrow()
            .roots
            .get(root)
            .is_some_and(|s| !s.stale && !s.linted)
    }

    /// Takes into their snapshots the lints of the programs whose analysis came back from a
    /// worker with them, before a newer compile pushes it out: the programs whose lints came.
    pub(super) fn take_lints_back(&self) -> Vec<PathBuf> {
        let back = self.semantic.borrow_mut().take_linted();

        back.into_iter()
            .filter(|root| {
                if !self.lints_wait(root) {
                    return false;
                }

                let (linted, stopped) = self.patience.closed_lints.run(|| {
                    self.at_priority(crate::semantic::Priority::Spare, || self.lint_program(root))
                });

                !stopped && linted
            })
            .collect()
    }

    /// `(linted, total)` programs whose closed files' lints are made or still to make,
    /// counting one whose lints a worker is making as still to make: the lints that keep the
    /// editor showing that the server is busy. `(0, 0)` when no program is checked, and while the
    /// workspace's files are scanned or a document is parsed on a thread: the programs are found
    /// from the documents, which wait for that.
    pub(crate) fn closed_lint_counts(&self) -> (usize, usize) {
        if self.scanning() || self.parsing() {
            return (0, 0);
        }

        let Some(entries) = self.diagnostic_entries() else {
            return (0, 0);
        };
        let waiting = entries.iter().filter(|root| self.lints_wait(root)).count();

        (entries.len() - waiting, entries.len())
    }

    /// Whether `lint_closed_files` has something to do.
    pub(crate) fn closed_lints_pending(&self) -> bool {
        // Not before the documents' parses and the scan are in: the programs come from them.
        !self.scanning()
            && !self.parsing()
            && (!self.linted_inline.borrow().is_empty() || !self.unlinted_programs().is_empty())
    }

    /// Lints the closed files of one program whose snapshot has none yet, with what the
    /// workers do given to anything else first (`Priority::Spare`): the programs whose lints
    /// were added, for their files' diagnostics to go out again.
    pub(crate) fn lint_closed_files(&self) -> Vec<PathBuf> {
        let mut back = self.take_lints_back();

        back.extend(self.linted_inline.take());

        if !back.is_empty() {
            return back;
        }

        let waiting = self.unlinted_programs();
        // One whose compile is kept first: its lints cost no compile.
        let root = {
            let cache = self.semantic.borrow();

            waiting
                .iter()
                .find(|root| cache.keeps(root, &self.import_dirs(root)))
                .or(waiting.first())
                .cloned()
        };
        let Some(root) = root else {
            return Vec::new();
        };

        let (linted, stopped) = self.patience.closed_lints.run(|| {
            self.at_priority(crate::semantic::Priority::Spare, || {
                self.lint_program(&root)
            })
        });

        // Neither stopped nor waiting for a worker, yet not linted (no compile to lint): the
        // snapshot stays as it is, rather than this being tried again and again.
        if !linted
            && !stopped
            && !self.semantic.borrow().compiles_waiting()
            && !self.semantic.borrow().spare_lent()
            && let Some(snapshot) = self.workspace_diagnostics.borrow_mut().roots.get_mut(&root)
        {
            snapshot.linted = true;
        }

        if !stopped && linted {
            vec![root]
        } else {
            Vec::new()
        }
    }

    pub(super) fn cached_workspace_diagnostics(
        &self,
        uri: &DocumentUri,
    ) -> Option<Vec<Diagnostic>> {
        if self.workspace_folders.is_empty() && self.documents.is_empty() {
            return None;
        }

        let env = &self.environment;
        let path = jaic::paths::file_identity(&*env.fs, Path::new(uri.path()));
        let state = self.workspace_diagnostics.borrow();
        let current = self.document(uri).ok().map(|doc| doc.key.0);
        let mut found: Option<Vec<Diagnostic>> = None;

        // A snapshot waiting for its lints shows those of the last snapshot of an unchanged
        // file, which the settings of that time made: the open document's own check has the
        // lints of the settings now.
        for snapshot in state.roots.values().filter(|s| !s.stale && s.linted) {
            if let Some(file) = snapshot.files.get(&path)
                && current.is_none_or(|stamp| stamp == file.stamp)
            {
                file.merge_into(found.get_or_insert_with(Vec::new));
            }
        }

        found
    }

    pub(crate) fn closed_workspace_diagnostics(
        &self,
        uri: &DocumentUri,
    ) -> Option<Vec<Diagnostic>> {
        if self.workspace_folders.is_empty() && self.documents.is_empty() {
            return None;
        }

        let env = &self.environment;
        let path = jaic::paths::file_identity(&*env.fs, Path::new(uri.path()));
        let state = self.workspace_diagnostics.borrow();
        let mut found: Option<Vec<Diagnostic>> = None;

        for file in state
            .roots
            .values()
            .filter_map(|s| s.files.get(&path))
            .chain(state.unreached.get(&path))
        {
            file.merge_into(found.get_or_insert_with(Vec::new));
        }

        found
    }

    /// Cached reports for all included workspace files, without starting foreground lint work,
    /// to be handed to a client: what [`Session::outdated_reports`] compares with.
    pub(crate) fn workspace_reports(&self) -> Option<Vec<WorkspaceReport>> {
        let reports = self.reports(None)?;

        let mut state = self.workspace_diagnostics.borrow_mut();

        state.handed = Some(diagnostics_hash(&reports));
        state.replaced = false;
        Some(reports)
    }

    /// Whether a snapshot stored since the client was last handed the workspace's reports makes
    /// them say something else: the client is to be told. Asked wherever a snapshot may have
    /// been stored; while indexing has more to store, the answer waits for its end.
    pub(crate) fn outdated_reports(&self) -> bool {
        {
            let state = self.workspace_diagnostics.borrow();

            if !state.replaced || state.handed.is_none() {
                return false;
            }
        }

        // What is pending is worked out from the documents, whose parses and the scan of the
        // folders come first.
        if self.scanning() || self.parsing() || self.workspace_diagnostics_pending() {
            return false;
        }

        let Some(reports) = self.reports(None) else {
            return false;
        };
        let now = diagnostics_hash(&reports);
        let mut state = self.workspace_diagnostics.borrow_mut();

        state.replaced = false;
        state.handed.replace(now) != Some(now)
    }

    /// Cached reports for the files of the program `root`, each with what every program
    /// says of it.
    pub(crate) fn program_reports(&self, root: &Path) -> Vec<WorkspaceReport> {
        self.reports(Some(root)).unwrap_or_default()
    }

    fn reports(&self, only: Option<&Path>) -> Option<Vec<WorkspaceReport>> {
        let state = self.workspace_diagnostics.borrow();

        if !state.active {
            return None;
        }

        let wanted = |path: &PathBuf| {
            only.is_none_or(|root| {
                state
                    .roots
                    .get(root)
                    .is_some_and(|s| s.files.contains_key(path))
            })
        };
        let mut files: BTreeMap<&PathBuf, Vec<&FileDiagnostics>> = BTreeMap::new();

        for snapshot in state.roots.values() {
            for (path, file) in snapshot.files.iter().filter(|(path, _)| wanted(path)) {
                files.entry(path).or_default().push(file);
            }
        }

        for (path, file) in state.unreached.iter().filter(|(path, _)| wanted(path)) {
            files.entry(path).or_default().push(file);
        }

        Some(
            files
                .into_iter()
                .filter_map(|(path, programs)| {
                    let uri = self.client_uri(path)?;
                    let (version, current) = match self.document(&uri) {
                        Ok(doc) => (Some(doc.version), Some(doc.key.0)),
                        Err(_) => (None, None),
                    };
                    let mut items = Vec::new();
                    let mut any = false;

                    for file in programs {
                        if current.is_none_or(|stamp| stamp == file.stamp) {
                            any = true;
                            file.merge_into(&mut items);
                        }
                    }

                    any.then(|| (uri.as_str().into(), version, items))
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::position::{Position, Range};

    fn at(line: u32, message: &str) -> Diagnostic {
        let position = Position {
            line,
            character: 0,
        };

        Diagnostic {
            compiler_code: None,
            range: Range {
                start: position,
                end: position,
            },
            severity: DiagnosticSeverity::Error,
            code: DiagnosticCode::Check,
            message: message.into(),
            related: Vec::new(),
        }
    }

    #[test]
    fn merge_keeps_the_first_of_equal_diagnostics_in_order() {
        let mut all = vec![at(1, "a"), at(2, "b")];

        merge(&mut all, &[at(2, "b"), at(3, "c"), at(3, "c"), at(1, "a")]);
        assert_eq!(all, [at(1, "a"), at(2, "b"), at(3, "c")]);
    }

    #[test]
    fn merging_a_large_file_is_not_quadratic() {
        let many: Vec<Diagnostic> = (0..40_000).map(|i| at(i, "x")).collect();
        let mut all = Vec::new();
        let started = std::time::Instant::now();

        merge(&mut all, &many);
        merge(&mut all, &many);
        assert_eq!(all.len(), many.len());
        assert!(
            started.elapsed() < std::time::Duration::from_secs(2),
            "{:?}",
            started.elapsed()
        );
    }
}
