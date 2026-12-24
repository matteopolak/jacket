//! Session settings, workspace folders and source snapshots.
use std::path::{Path, PathBuf};
use std::rc::Rc;

use jaic::ide::lint_compile::CheckLimits;

use super::Session;
use crate::{DocumentUri, Error, Limits, VirtualSources};

impl Session {
    /// Steps one compile-time evaluation may run before it fails (`0`: no limit).
    pub fn set_evaluation_budget(&mut self, steps: u64) {
        let seconds = self.check_limits.seconds.unwrap_or(0.0);

        self.change_limits(CheckLimits::new(steps, seconds));
    }

    /// Seconds a whole check may take before it stops with partial results (`0`: no limit).
    pub fn set_check_time_limit(&mut self, seconds: f64) {
        let steps = self.check_limits.eval_steps;
        let steps = if steps == u64::MAX {
            0
        } else {
            steps
        };

        self.change_limits(CheckLimits::new(steps, seconds));
    }

    /// The steps from which a compile-time evaluation shows its cost.
    pub fn set_cost_lens_steps(&mut self, steps: u64) {
        self.change_limits(CheckLimits {
            hint_steps: steps,
            ..self.check_limits
        });
    }

    /// Whether to send `jai/compileTimeLimit` when a limit stops compile-time code.
    pub fn set_limit_notices(&mut self, on: bool) {
        self.limit_notices = on;
    }

    fn change_limits(&mut self, limits: CheckLimits) {
        if self.check_limits != limits {
            self.check_limits = limits;
            self.polymorph_index.borrow_mut().clear();
            self.call_graphs.borrow_mut().clear();
            self.semantic.borrow_mut().set_limits(limits);
            self.workspace_diagnostics.borrow_mut().invalidate_all();
        }
    }

    /// Turn auto-import completion on or off.
    pub fn set_auto_import(&mut self, on: bool) {
        self.auto_import = on;
    }

    /// Choose what accepting a procedure completion inserts.
    pub fn set_call_snippets(&mut self, mode: crate::call_snippets::CallSnippets) {
        self.call_snippets = mode;
    }

    /// Say whether the client renders snippet completion items; call parentheses and
    /// statement skeletons are only inserted when it does.
    pub fn set_snippet_support(&mut self, on: bool) {
        self.snippet_support = on;
    }

    /// Say whether the client takes snippet edits in a workspace edit; code actions with tab
    /// stops are plain edits without them.
    pub fn set_snippet_edits(&mut self, on: bool) {
        self.snippet_edits = on;
    }

    /// The client's workspace folders (absolute paths).
    /// Messages for the user the server has found since the last call (a settings file that
    /// does not parse), each to be sent once.
    pub fn take_logs(&self) -> Vec<String> {
        let mut logs = self.index.borrow_mut().take_logs();

        logs.extend(self.semantic.borrow_mut().take_logs());
        logs
    }

    /// Messages for the user (see `take_logs` for the log lines).
    pub fn take_messages(&self) -> Vec<String> {
        self.index
            .borrow_mut()
            .take_messages()
            .into_iter()
            .filter(|(config, _)| {
                // An open settings file shows its own problems.
                !config
                    .as_ref()
                    .and_then(|path| self.open_file_uri(path))
                    .is_some_and(|uri| self.lint_configs.contains_key(&uri))
            })
            .map(|(_, message)| message)
            .collect()
    }

    /// How many programs the type checker has compiled for this session, and how many of them
    /// are kept (for tests and the benchmark: an edit that needs no compile leaves the first
    /// number alone, and the second stays bounded).
    pub fn compile_counts(&self) -> (usize, usize) {
        self.semantic.borrow().counts()
    }

    /// How many edits inside one body changed the facts of other bodies too, as one that made or
    /// took back an instance does.
    pub(crate) fn reaching_edits(&self) -> usize {
        self.semantic.borrow().reaching()
    }

    /// The hashes made and bytes copied for text on this thread so far (for tests and the
    /// benchmark): an edit hashes its document once and copies it into one shared text.
    pub fn text_work(&self) -> crate::semantic::TextWork {
        crate::semantic::text_work()
    }

    /// The compiles so far and what they cost, interrupted ones included (`jai/stats`).
    pub fn compile_work(&self) -> crate::semantic::CompileWork {
        self.semantic.borrow().work()
    }

    /// Keeps the log `compile_log` returns from now on. It is off by default: each record names
    /// every file its compile read, so a long session would hold them all.
    pub fn record_compile_log(&mut self, on: bool) {
        self.semantic.borrow_mut().record_log(on);
    }

    /// Every program compiled, and every procedure body replaced in a kept compile, since
    /// `record_compile_log` was turned on, oldest first, with the files each read. A checker
    /// reads it to see what an edit cost: an edit in one file leaves the programs without that
    /// file out of it.
    pub fn compile_log(&self) -> Vec<crate::semantic::CompileRecord> {
        self.semantic.borrow().log().to_vec()
    }

    /// The files each program's compile has read so far, as the session tracks them (what
    /// decides whether an edit checks the program again): the kept compiles' and the
    /// workspace diagnostics' snapshots, queries made after a compile included. For tests and
    /// checkers: `compile_log` only lists the files a compile loaded.
    pub fn files_read(&self) -> Vec<crate::semantic::ProgramReads> {
        let mut all = self.semantic.borrow().files_read();

        all.extend(self.workspace_diagnostics.borrow().files_read());
        all
    }

    /// How many replaced compiles wait to be freed by `background_work` (for tests).
    pub fn retired_compiles(&self) -> usize {
        self.semantic.borrow().retired()
    }

    /// Coverage for the current open buffer and its real analysis context. A lack
    /// of file-local diagnostics is not proof that the compiler reached the file.
    #[cfg(feature = "testing")]
    pub fn semantic_coverage(
        &self,
        uri: &DocumentUri,
    ) -> Result<Option<crate::semantic::SemanticCoverage>, Error> {
        let doc = self.document(uri)?;
        let probe = &doc.text;
        let base = self.with_semantic(uri, probe, |analysis, path| Some(analysis.coverage(path)));

        if base.as_ref().is_some_and(|coverage| coverage.source_loaded) {
            return Ok(base);
        }

        Ok(self
            .with_semantic_at(uri, probe, 0, |analysis, path, _| {
                let coverage = analysis.coverage(path);
                coverage.source_loaded.then_some(coverage)
            })
            .map(|(coverage, _)| coverage)
            .or(base))
    }

    /// Whether the compiler resolved this position to a built-in without a source declaration.
    /// Coverage tools use this to distinguish primitive types from missing navigation.
    pub fn semantic_builtin_reference(
        &self,
        uri: &DocumentUri,
        position: crate::Position,
    ) -> Result<bool, Error> {
        let doc = self.document(uri)?;
        let byte = doc.index.byte(&doc.text, position);

        Ok(self
            .with_semantic_at(uri, &doc.text, byte, |analysis, path, at| {
                let (file, at) = analysis.at(path, at)?;
                let facts = analysis.compiler.ed.facts()?;

                if facts.refs_at(file, at).is_empty() {
                    return None;
                }

                Some(analysis.compiler.ide_builtin_reference(file, at))
            })
            .is_some_and(|(builtin, _)| builtin))
    }

    /// The procedures a plain scope lookup gives the name at `position`, independent of the
    /// references the compile recorded (see `Analysis::scope_procedures`), as `(file URI,
    /// start position)`. `None` when the position is not a name that lookup applies to.
    /// Coverage tools compare it with `definition`.
    pub fn semantic_scope_targets(
        &self,
        uri: &DocumentUri,
        position: crate::Position,
    ) -> Result<Option<Vec<(String, crate::Position)>>, Error> {
        let doc = self.document(uri)?;
        let byte = doc.index.byte(&doc.text, position);
        let found = self
            .with_semantic_at(uri, &doc.text, byte, |analysis, path, at| {
                analysis.scope_procedures(path, at)
            })
            .map(|(found, _)| found);

        Ok(found.map(|found| {
            found
                .into_iter()
                .filter_map(|(path, text, start, _)| {
                    let target = self.client_uri(Path::new(&path))?;
                    let at = crate::position::LineIndex::new(&text)
                        .position(&text, start)
                        .ok()?;

                    Some((target.as_str().to_string(), at))
                })
                .collect()
        }))
    }

    /// Queue a message for the user (`window/showMessage`), sent once.
    pub fn notify(&self, message: String) {
        self.index.borrow_mut().notify(message);
    }

    /// Drop everything cached (compiles, scans) after a failure: it is rebuilt on demand.
    pub fn reset_caches(&self) {
        self.polymorph_index.borrow_mut().clear();
        self.call_graphs.borrow_mut().clear();
        // What the metaprograms did is not lost with the compiles that recorded it.
        self.semantic.borrow_mut().reset();
        *self.index.borrow_mut() = crate::auto_import::Index::default();
        self.synced_builds.set(0);
        self.touch();
    }

    /// Allow or withhold running the workspace's compile-time code (`#run`, build
    /// metaprograms, computed `#insert`). Trusted by default. A change drops the compiles made
    /// under the other setting; the caller republishes diagnostics.
    pub fn set_trusted(&mut self, trusted: bool) {
        if self.workspace_trusted.get() != trusted {
            self.workspace_diagnostics.borrow_mut().clear();
            self.polymorph_index.borrow_mut().clear();
            self.call_graphs.borrow_mut().clear();
            self.semantic.borrow_mut().set_trusted(trusted);
            self.workspace_trusted.set(trusted);
            // Without trust nothing runs, so discovery falls back to the static scan; what
            // earlier runs recorded goes with the cache.
            let mut index = self.index.borrow_mut();

            index.record_builds(std::collections::BTreeMap::new());
            index.probed.clear();
            index.import_dirs.clear();
            self.synced_builds.set(0);
            self.touch();
        }
    }

    /// Whether trusted compile-time code runs with real effects (`compileTime.runInEditor`, on
    /// by default). Off, it runs in the sandbox and a value it could only fake is flagged.
    pub fn set_run_in_editor(&mut self, on: bool) {
        if self.run_in_editor.get() != on {
            self.run_in_editor.set(on);
            self.workspace_diagnostics.borrow_mut().invalidate_all();
            self.polymorph_index.borrow_mut().clear();
            self.call_graphs.borrow_mut().clear();
            self.semantic.borrow_mut().set_run_in_editor(on);
            self.touch();
        }
    }

    /// Compile-time service answers that compiles read as pending have arrived: check again.
    /// Returns whether any did.
    pub fn take_service_arrivals(&mut self) -> bool {
        let arrived = self
            .environment
            .services
            .as_ref()
            .is_some_and(|services| services.take_arrivals());

        if arrived {
            self.semantic.borrow_mut().forget_compiles();
            self.workspace_diagnostics.borrow_mut().invalidate_all();
            self.call_graphs.borrow_mut().clear();
            self.touch();
        }

        arrived
    }

    /// Some compile-time service answer is still pending.
    pub fn services_waiting(&self) -> bool {
        self.environment
            .services
            .as_ref()
            .is_some_and(|services| services.waiting())
    }

    /// Whether the workspace's compile-time code may run (see `set_trusted`); true by
    /// default.
    pub fn trusted(&self) -> bool {
        self.workspace_trusted.get()
    }

    pub(crate) fn semantic_revision(&self) -> u64 {
        self.generation.get()
    }

    /// The inputs of a compile may have changed.
    pub(super) fn touch(&self) {
        self.shape_generation.set(self.shape_generation.get() + 1);
        self.touch_text();
    }

    /// The text of a source file changed and its shape did not (see `buffer_edited`): the
    /// inputs of a compile changed, but the programs and what they reach did not.
    pub(super) fn touch_text(&self) {
        self.generation.set(self.generation.get() + 1);
        self.inputs.borrow_mut().clear();
        *self.open_file_identities.borrow_mut() = None;
    }

    /// Where `jaifmt` is (`formatter.path`); none means look for it.
    pub fn set_formatter_path(&mut self, path: Option<PathBuf>) {
        self.formatter_path = path;
    }

    /// Sets the client's workspace folders, where projects without a `jacket.toml` are inferred.
    /// Duplicates are dropped, and every compile's inputs count as changed.
    pub fn set_workspace_folders(&mut self, folders: Vec<PathBuf>) {
        self.checked_unbuilt.borrow_mut().clear();
        self.workspace_diagnostics.borrow_mut().invalidate_all();
        self.polymorph_index.borrow_mut().clear();
        self.call_graphs.borrow_mut().clear();
        let mut keys: Vec<_> = Vec::with_capacity(folders.len());

        for key in folders.iter().map(|p| jaic::paths::identity_spelling(p)) {
            if !keys.contains(&key) {
                keys.push(key);
            }
        }

        self.workspace_folders = keys;

        let env = &self.environment;
        let identities = self
            .workspace_folders
            .iter()
            .map(|dir| jaic::paths::file_identity(&*env.fs, dir))
            .collect();

        self.semantic.borrow_mut().set_syntax_folders(identities);
        self.workspace_scanner
            .borrow_mut()
            .scan(env, &self.workspace_folders);

        self.touch();
    }

    /// A file changed on disk (`created_or_deleted` when it appeared or went away): what was
    /// read from it is read again.
    pub fn file_changed(&mut self, path: &Path, created_or_deleted: bool) {
        self.inputs_changed(path, created_or_deleted, true, false);
    }

    pub(super) fn buffer_changed(&mut self, path: &Path, created_or_deleted: bool) {
        self.inputs_changed(path, created_or_deleted, false, false);
    }

    /// The text of the open source file `path` was edited, and `shape_kept` says the lines that
    /// decide which programs there are and which files they reach (`crate::auto_import::shape_lines`)
    /// are as they were: the programs and what they reach are then as they were too.
    pub(super) fn buffer_edited(&mut self, path: &Path, shape_kept: bool) {
        self.inputs_changed(path, false, false, shape_kept);
    }

    /// Whether a change of `path` on disk alters nothing the compiles hold: an open document's
    /// buffer is what they read, and a file whose text is the one every finished compile read
    /// (the hash its build recorded, and what each kept compile read) is the same file.
    fn disk_change_is_invisible(&self, path: &Path) -> bool {
        // The compiles read an open source file from its buffer, but a settings file from the
        // text last saved: saving it changes what they read.
        if let Some(uri) = self.open_file_uri(path) {
            return !self.saved_configs.contains_key(&uri);
        }

        let env = &self.environment;

        if self.semantic.borrow().compiles_waiting() {
            return false;
        }

        let Some(bytes) = env.fs.read(path) else {
            return false;
        };
        let key = self.key(env, path);
        let hash = crate::semantic::text_hash(&bytes);

        // A build's record is of the last time it ran: a compile kept since may have read
        // another text, and what it found is of that text.
        let stale = |read: &Option<u64>| *read != Some(hash);

        if self.semantic.borrow().stamps_of(&key).iter().any(stale)
            || self
                .workspace_diagnostics
                .borrow()
                .stamps_of(&key)
                .any(|read| stale(&read))
        {
            return false;
        }

        let index = self.index.borrow();
        let mut seen = false;

        for facts in index.builds.values() {
            match facts.sources.get(&key) {
                Some(&was) if was == hash => seen = true,
                Some(_) => return false,
                None => {}
            }
        }

        seen
    }

    /// Whether `path`, a settings file, now says what the compiles that read it saw: only its
    /// comments or blank lines changed.
    fn settings_say_the_same(&self, path: &Path) -> bool {
        let env = &self.environment;
        let key = self.key(env, path);
        let text = match self.open_file_uri(path) {
            Some(uri) => self.document_text(&uri).ok().map(|t| t.as_bytes().to_vec()),
            None => env.fs.read(path),
        };
        let Some(text) = text else {
            return false;
        };
        let now = crate::semantic::meaning_stamp(&key, &text);
        let seen = self.semantic.borrow().stamps_of(&key);

        !seen.is_empty() && seen.iter().all(|stamp| *stamp == Some(now))
    }

    fn inputs_changed(
        &mut self,
        path: &Path,
        created_or_deleted: bool,
        disk: bool,
        shape_kept: bool,
    ) {
        if !created_or_deleted
            && path.extension().is_some_and(|e| e == "toml")
            && !self.semantic.borrow().compiles_waiting()
            && self.settings_say_the_same(path)
        {
            return;
        }

        if disk && !created_or_deleted && self.disk_change_is_invisible(path) {
            return;
        }

        if shape_kept {
            self.touch_text();
        } else {
            self.touch();
        }

        if created_or_deleted {
            self.semantic.borrow_mut().forget_paths();
        }

        let path = self.key(&self.environment, path);
        let path = path.as_path();

        self.semantic.borrow().stdlib.touched(path);

        // A program that left no facts is checked again when what it read changed.
        self.checked_unbuilt.borrow_mut().retain(|_, reads| {
            if created_or_deleted {
                !reads.concerns(path)
            } else {
                !reads.reads_content(path)
            }
        });

        // The reads it checks are recorded under canonical keys.
        self.workspace_diagnostics
            .borrow_mut()
            .invalidate(path, created_or_deleted);

        if disk {
            self.semantic
                .borrow_mut()
                .invalidate(path, created_or_deleted);
        }

        self.polymorph_index
            .borrow_mut()
            .invalidate(path, created_or_deleted);
        self.stdlib_reader
            .borrow_mut()
            .changed(path, created_or_deleted);
        let mut index = self.index.borrow_mut();

        if created_or_deleted {
            index.created_or_deleted(path);
        } else if shape_kept {
            index.changed_text(path);
        } else {
            index.changed(path);
        }

        drop(index);

        // The warning about a `#load`ed file nothing can read depends on whether the file exists.
        if created_or_deleted && self.analyses.values().any(|a| !a.loads.is_empty()) {
            self.rebuild();
        }
    }

    /// The limits the session was made with.
    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// The text of every open Jai document, by path. `jacket.toml` files are left out.
    pub fn source_snapshot(&self) -> VirtualSources {
        VirtualSources {
            files: self
                .documents
                .iter()
                .map(|(uri, doc)| (uri.path().to_owned(), doc.text.to_string()))
                .collect(),
        }
    }

    /// The document's text with every change so far. Fails when it is not open.
    pub fn document_text(&self, uri: &DocumentUri) -> Result<&str, Error> {
        if let Some((_, config)) = self.config_document(uri) {
            return Ok(config.text.as_ref());
        }

        Ok(self.document(uri)?.text.as_ref())
    }

    /// The version the client last sent for the document. Fails when it is not open.
    pub fn version(&self, uri: &DocumentUri) -> Result<i32, Error> {
        if let Some((_, config)) = self.config_document(uri) {
            return Ok(config.version);
        }

        Ok(self.document(uri)?.version)
    }

    /// Keeps the stdlib's auto-import index in `dir` between runs, so a start while the stdlib
    /// is unchanged does not read it again.
    pub fn set_index_store(&mut self, dir: Option<PathBuf>) {
        self.index_store = dir;
    }

    /// Where the dependency hints of a `jacket.toml` come from (see `DependencySource`).
    pub fn set_dependency_source(&mut self, source: Rc<dyn crate::manifest::dependencies::Source>) {
        self.dependency_source = Some(source);
    }

    /// A dependency lookup is still running.
    pub fn dependency_lookups_waiting(&self) -> bool {
        self.dependency_source
            .as_ref()
            .is_some_and(|source| source.waiting())
    }

    /// A dependency lookup finished since the last call: the hints are worth asking for again.
    pub fn take_dependency_arrivals(&self) -> bool {
        self.dependency_source
            .as_ref()
            .is_some_and(|source| source.take_arrivals())
    }
}
