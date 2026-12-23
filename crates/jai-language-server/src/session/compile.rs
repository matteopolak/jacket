//! Rebuilding analyses and running semantic compiles for a document.
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use super::{CompileInputs, Session};
use crate::analysis::Span;
use crate::semantic::{self};
use crate::{Diagnostic, DiagnosticCode, DiagnosticSeverity, DocumentUri, analysis::Analysis};

impl Session {
    pub(super) fn rebuild(&mut self) {
        // Opening, closing or editing one document leaves the others as they were: an
        // analysis of the same text is kept. One with `#load`s is built again, because the
        // warnings about files that are not open depend on which documents are.
        let mut analyses: BTreeMap<DocumentUri, Rc<Analysis>> = BTreeMap::new();

        for (uri, document) in &self.documents {
            // Its parse is on a thread: the last analysis stands until it comes in.
            if document.parsing {
                analyses.extend(self.analysis_for(uri).map(|a| (uri.clone(), a.clone())));
                continue;
            }

            if let Some((key, parse)) = document.take_edit_parse() {
                self.semantic.borrow_mut().offer_edit_parse(key, parse);
            }

            let outline = document.take_outline();
            let kept = self
                .analysis_for(uri)
                .filter(|a| outline.is_none() && a.loads.is_empty() && a.key == document.key);

            if let Some(kept) = kept {
                analyses.insert(uri.clone(), kept.clone());
                continue;
            }

            let mut analysis = outline.unwrap_or_else(|| {
                let ide = document.ide_text();
                // With damage masked out, what is analysed is not the document's text.
                let built_key = match ide {
                    Cow::Borrowed(_) => document.key,
                    Cow::Owned(_) => crate::semantic::text_key(&ide),
                };
                let mut analysis =
                    Analysis::build(&ide, built_key, document.ide_syntax(), uri, self.limits);

                analysis.key = document.key;
                analysis
            });

            for span in &document.lexical_damage {
                let end = document.text[span.start..span.end]
                    .find('\n')
                    .map_or(span.end, |n| span.start + n);

                analysis.diagnostic(&document.index, &document.text, Span::new(span.start, end), DiagnosticSeverity::Error, DiagnosticCode::Lexer,
                    "Incomplete lexical edit; this literal or comment is omitted from IDE analysis.");
            }

            let unreadable =
                self.unreadable_loads(&analysis.loads, &document.index, &document.text);

            analysis.diagnostics.extend(unreadable);
            analyses.insert(uri.clone(), Rc::new(analysis));
        }

        let mut replaced = Vec::new();

        for (uri, analysis) in &analyses {
            let known = self
                .parsed
                .get(uri)
                .is_some_and(|p| Rc::ptr_eq(&p.analysis, analysis));

            if analysis.complete && !known {
                let parsed = super::Parsed {
                    analysis: analysis.clone(),
                    text: self.documents[uri].text.clone(),
                };

                replaced.extend(self.parsed.insert(uri.clone(), parsed).map(|p| p.analysis));
            }
        }

        let documents = &self.documents;

        replaced.extend(
            self.parsed
                .extract_if(.., |uri, _| !documents.contains_key(uri))
                .map(|(_, p)| p.analysis),
        );
        replaced.extend(std::mem::replace(&mut self.analyses, analyses).into_values());

        // A large file's outline takes the loop milliseconds to free.
        for analysis in replaced {
            if let Ok(analysis) = Rc::try_unwrap(analysis) {
                self.parses.free(analysis);
            }
        }
    }

    /// A warning on each of `loads` (in `text`) whose file nothing can read: no open document
    /// and no file the environment can see. A file the environment can read is loaded by the
    /// compile, so only then does the syntax-only view warn.
    pub(super) fn unreadable_loads(
        &self,
        loads: &[(DocumentUri, Span)],
        index: &crate::position::LineIndex,
        text: &str,
    ) -> Vec<Diagnostic> {
        loads
            .iter()
            .filter(|(target, _)| self.document(target).is_err() && self.source(target).is_none())
            .filter_map(|(_, span)| {
                crate::analysis::diagnostic_at(
                    index,
                    text,
                    *span,
                    DiagnosticSeverity::Warning,
                    DiagnosticCode::Source,
                    "The #load file is not open in this session; \
                     no filesystem fallback is permitted.",
                )
            })
            .collect()
    }

    /// The document a check of `uri` starts from: an open document that `#load`s it (directly or
    /// not) and is loaded by none, else `uri` itself.
    pub(crate) fn root(&self, uri: &DocumentUri) -> DocumentUri {
        let actual = self.document_uri(uri).unwrap_or_else(|| uri.clone());
        let uri = &actual;
        let loaded = self.loaded_documents();

        if !loaded.contains(uri) {
            return uri.clone();
        }

        self.documents
            .keys()
            .find(|d| !loaded.contains(*d) && self.reachable(d).contains(&uri))
            .unwrap_or(uri)
            .clone()
    }

    /// The open documents whose `root` is `root`. Calling `root` for each would walk every load
    /// again for every document.
    pub(crate) fn documents_under(&self, root: &DocumentUri) -> Vec<&DocumentUri> {
        let loaded = self.loaded_documents();
        let mut roots: BTreeMap<&DocumentUri, &DocumentUri> = BTreeMap::new();

        for top in self.documents.keys().filter(|d| !loaded.contains(*d)) {
            for reached in self.reachable(top) {
                roots.entry(reached).or_insert(top);
            }
        }

        self.documents
            .keys()
            .filter(|uri| {
                let top = loaded.contains(*uri).then(|| roots.get(uri)).flatten();

                top.copied().unwrap_or(uri) == root
            })
            .collect()
    }

    /// Every file some analysis `#load`s.
    fn loaded_documents(&self) -> BTreeSet<DocumentUri> {
        self.load_walks.set(self.load_walks.get() + 1);
        self.analyses
            .values()
            .flat_map(|a| {
                a.loads
                    .iter()
                    .map(|(target, _)| self.document_uri(target).unwrap_or_else(|| target.clone()))
            })
            .collect()
    }

    /// How many times the files loaded by others were collected.
    pub fn load_walks(&self) -> usize {
        self.load_walks.get()
    }

    /// What a compile of the program containing `uri` needs, with `uri`'s text replaced by
    /// `text`: the open files, the program's root file and the module folders searched.
    pub(super) fn compile_inputs(&self, uri: &DocumentUri, text: &str) -> Option<CompileInputs> {
        let key = self.document_uri(uri)?;
        let uri = &key;
        // The document's own text (as most requests pass it) needs no comparing: any change to
        // a document moves the generation on.
        let own = self.is_own_text(uri, text);

        if let Some((.., inputs)) =
            self.inputs
                .borrow()
                .iter()
                .find(|(generation, last, last_text, _)| {
                    *generation == self.generation.get()
                        && last == uri
                        && match last_text {
                            None => own,
                            Some(last_text) => last_text == text,
                        }
                })
        {
            return Some(inputs.clone());
        }

        let inputs = self.work_out_inputs(uri, text)?;

        if self.builds_skipped.replace(false) {
            return Some(inputs);
        }

        let mut memo = self.inputs.borrow_mut();

        if memo.len() == 2 {
            memo.remove(0);
        }

        memo.push((
            self.generation.get(),
            uri.clone(),
            (!own).then(|| text.to_string()),
            inputs.clone(),
        ));
        Some(inputs)
    }

    /// Whether `text` is the open document's own buffer, not a copy or an edited probe.
    fn is_own_text(&self, uri: &DocumentUri, text: &str) -> bool {
        self.document(uri).is_ok_and(|d| {
            std::ptr::eq(d.text.as_ptr(), text.as_ptr()) && d.text.len() == text.len()
        })
    }

    fn work_out_inputs(&self, uri: &DocumentUri, text: &str) -> Option<CompileInputs> {
        let environment = &self.environment;
        let mut known = Vec::new();
        let files: BTreeMap<PathBuf, Arc<[u8]>> = self
            .documents
            .iter()
            .map(|(u, d)| {
                let same = u != uri
                    || (std::ptr::eq(text.as_ptr(), d.text.as_ptr()) && text.len() == d.text.len())
                    || text == &*d.text;

                if same {
                    // The document's own allocation, not a copy; its key is its hash.
                    let bytes = d.ide_bytes();

                    if d.lexical_damage.is_empty() {
                        known.push((bytes.clone(), d.key.0));
                    }

                    return (PathBuf::from(u.path()), bytes);
                }

                // An edit whose lines lex clean leaves a clean text clean, so the copy needs no
                // lexing of its own.
                let damage =
                    if crate::lexical_recovery::lexes_clean(&d.text, &d.syntax().lexed, text)
                        == Some(true)
                    {
                        Vec::new()
                    } else {
                        crate::lexical_recovery::update(
                            &d.text,
                            text,
                            &jaic::lexer::Lexed::new(jaic::source::FileId(0), text),
                            &d.lexical_damage,
                        )
                    };
                let view = crate::lexical_recovery::mask(text, &damage)
                    .map_or(Cow::Borrowed(text), Cow::Owned);

                crate::semantic::copied(view.len());
                (PathBuf::from(u.path()), Arc::from(view.as_bytes()))
            })
            .collect();

        {
            let mut cache = self.semantic.borrow_mut();

            for (bytes, hash) in &known {
                cache.note_text_hash(bytes, *hash);
            }
        }

        self.run_unrecorded_builds(uri, &files);
        // Which program the document is in does not hang on its text: the last answer's, for
        // the same document and generation, holds unless a build has run since (which drops
        // that answer) or was put off.
        let placed = self
            .inputs
            .borrow()
            .iter()
            .find(|m| m.0 == self.generation.get() && m.1 == *uri && !self.builds_skipped.get())
            .map(|m| (m.3.1.clone(), m.3.2.clone()));
        let (root, dirs) = match placed {
            Some(placed) => placed,
            None => self.place(environment, uri, &files),
        };

        Some((Arc::new(files), root, dirs))
    }

    /// Whether a build that may own `uri` is still being run on a worker, with nothing yet
    /// saying it does. What waits for this check then waits for the run, as for any compile.
    ///
    /// ```text
    /// if self.awaiting_build(uri) {
    ///     return Err(Error::CheckUnavailable);
    /// }
    /// ```
    pub(crate) fn awaiting_build(&self, uri: &DocumentUri) -> bool {
        let Ok(doc) = self.document(uri) else {
            return false;
        };

        // Choosing the program runs the builds that have not run.
        if self.compile_inputs(uri, &doc.text).is_none() {
            return false;
        }

        let builds = self.builds_without_facts(uri);
        let mut cache = self.semantic.borrow_mut();
        let running = builds.iter().any(|entry| cache.is_compiling(entry));

        if running {
            cache.wait_for_compile();
        }

        running
    }

    /// The program `uri` is compiled in: its root and import folders. The open document no
    /// other open document loads is compiled from the project's entry file (which may load
    /// it, or build it from a metaprogram), so the files of the program that are not open are
    /// checked too.
    fn place(
        &self,
        environment: &semantic::Environment,
        uri: &DocumentUri,
        files: &BTreeMap<PathBuf, Arc<[u8]>>,
    ) -> (PathBuf, Vec<PathBuf>) {
        let open_root = self.root(uri);
        let root = match self.project_root(uri) {
            Some(entry) if environment.fs.is_file(&entry) || files.contains_key(&entry) => entry,
            _ => PathBuf::from(open_root.path()),
        };
        // Untrusted: the metaprogram that would build the open file does not run, so the file
        // is its own program.
        let root = if !self.trusted() && self.is_build_metaprogram(&root) {
            PathBuf::from(open_root.path())
        } else {
            root
        };
        let dirs = self.import_dirs(&root);

        (root, dirs)
    }

    /// Run `query` on the type-checked program containing `uri`, its text replaced by `text`.
    pub(crate) fn with_semantic<T>(
        &self,
        uri: &DocumentUri,
        text: &str,
        query: impl FnOnce(&mut semantic::Analysis, &Path) -> Option<T>,
    ) -> Option<T> {
        self.run_semantic(uri, text, query).ok().flatten()
    }

    /// `with_semantic`, saying why there was no check when there was none. An edit inside one
    /// procedure body costs that body, not the program: the analysis then answers through
    /// `Analysis::at` and `Analysis::doc_span`.
    pub(crate) fn run_semantic<T>(
        &self,
        uri: &DocumentUri,
        text: &str,
        query: impl FnOnce(&mut semantic::Analysis, &Path) -> Option<T>,
    ) -> Result<Option<T>, Unchecked> {
        let environment = &self.environment;

        if !self.may_compile() {
            return self.with_cached_semantic(uri, text, query).ok_or_else(|| {
                self.want_compile(uri, text);
                Unchecked::Deferred
            });
        }

        let (files, root, dirs) = self.compile_inputs(uri, text).ok_or(Unchecked::Failed)?;
        let mut cache = self.semantic.borrow_mut();
        let analysis = cache
            .analyze(environment, &root, &dirs, files)
            .ok_or(Unchecked::Failed)?;
        let path = Path::new(uri.path());

        analysis.focus(path);
        let answer = query(analysis, path);

        self.sync_builds(&cache);
        Ok(answer)
    }

    /// Like `with_semantic`, but only on a compile that is already kept: `None` when there is
    /// none (nothing is compiled), else what `query` answered.
    pub(crate) fn with_cached_semantic<T>(
        &self,
        uri: &DocumentUri,
        text: &str,
        query: impl FnOnce(&mut semantic::Analysis, &Path) -> Option<T>,
    ) -> Option<Option<T>> {
        let environment = &self.environment;
        let (files, root, dirs) = self.compile_inputs(uri, text)?;
        let mut cache = self.semantic.borrow_mut();
        let analysis = cache.cached(environment, &root, &dirs, &files)?;
        let path = Path::new(uri.path());

        analysis.focus(path);
        Some(query(analysis, path))
    }

    /// Whether the compiles leave the bodies of library procedures nothing observes unchecked
    /// (on by default; the answers do not depend on it, only the time a check takes).
    pub fn defer_library_bodies(&self, on: bool) {
        self.semantic.borrow_mut().set_defer_library_bodies(on);
    }

    /// Library bodies the kept compiles left unchecked, and how many of those something later
    /// needed (compile-time code, the lints).
    pub fn deferred_library_bodies(&self) -> (u64, u64) {
        self.semantic.borrow().library_body_counts()
    }

    /// Whether a compile may be made now: always, until `defer_compiles` turns it off for
    /// requests (the diagnostics and `warm_pending` still compile, under `background`).
    pub(crate) fn may_compile(&self) -> bool {
        !self.defer_compiles.get() || self.background.get() > 0
    }

    /// Compile on worker threads from now on (see `semantic::Cache::use_workers`): `wake` is
    /// called on a worker after each compile, and `collect_compiles` then keeps it. The
    /// stdlib's module index is read on a thread of its own too, which calls `wake` once done,
    /// and so are the workspace's files scanned and the open documents parsed.
    pub fn compile_on_workers(&mut self, wake: Arc<dyn Fn() + Send + Sync>) {
        self.parses.use_thread(wake.clone(), self.limits);
        self.stdlib_reader.borrow_mut().use_thread(wake.clone());
        self.workspace_scanner.borrow_mut().use_thread(wake.clone());
        self.semantic.borrow_mut().use_workers(wake);
    }

    /// See `JsonSession::debug_panic_in_next_background_job`.
    pub(crate) fn debug_panic_next_job(&self) {
        self.semantic.borrow().debug_panic_next_job();
    }

    /// Keeps the compiles the workers finished; whether any was kept, so what waited for one
    /// can be done again.
    pub fn collect_compiles(&self) -> bool {
        let mut cache = self.semantic.borrow_mut();
        let kept = cache.collect();

        self.sync_builds(&cache);
        kept
    }

    /// Whether a request is being answered (see `semantic::Cache::set_answering`); returns what
    /// it was before.
    pub(crate) fn set_answering(&self, answering: bool) -> bool {
        self.semantic.borrow_mut().set_answering(answering)
    }

    /// Whether the request being answered asks for diagnostics (see
    /// `semantic::Cache::set_patient`); returns what it was before.
    pub(crate) fn set_patient(&self, patient: bool) -> bool {
        self.semantic.borrow_mut().set_patient(patient)
    }

    /// Whether a request was answered from an older compile since the last call (see
    /// `checked`).
    pub(crate) fn take_answered_older(&self) -> bool {
        self.answered_older.take()
    }

    /// Moves each time a compile is asked of the workers (see `semantic::Cache::handed_over`).
    pub(crate) fn handed_over(&self) -> u64 {
        self.semantic.borrow().handed_over()
    }

    /// Compiles made for what waited on them may make room again (see
    /// `semantic::Cache::unpin`).
    pub(crate) fn unpin_compiles(&self) {
        self.semantic.borrow_mut().unpin();
    }

    /// Whether workers are compiling something `collect_compiles` has not kept yet.
    pub fn compiles_waiting(&self) -> bool {
        self.semantic.borrow().compiles_waiting()
    }

    /// Whether workers are compiling something that is still wanted: a request that needed a
    /// compile is answered again when it lands. A compile that newer text stopped is not
    /// waited for, though its worker is busy with it.
    pub(crate) fn compiles_awaited(&self) -> bool {
        self.semantic.borrow().compiles_awaited()
    }

    /// Whether indexing waits for the lints a worker makes of a program's compile: the next
    /// program is compiled beside them when memory allows, else (or once it is) it waits.
    pub fn lints_in_hand(&self) -> bool {
        self.indexing_held.get() && self.semantic.borrow().spare_lent()
    }

    /// Lets the compiles made until the guard drops through while requests may not compile.
    pub(crate) fn background(&self) -> Background<'_> {
        self.background.set(self.background.get() + 1);
        Background(self)
    }

    /// Remembers that `text` of `uri` wanted a compile a request did not make, and that the
    /// answer is not what a compile of it gives. The document's own text is compiled for its
    /// diagnostics anyway, so it only fills an empty slot.
    pub(crate) fn want_compile(&self, uri: &DocumentUri, text: &str) {
        self.stale_used.set(true);
        let mut pending = self.compile_pending.borrow_mut();

        if !self.is_own_text(uri, text) {
            *pending = Some((uri.clone(), Some(text.to_string())));
        } else if pending.is_none() {
            *pending = Some((uri.clone(), None));
        }
    }

    /// Whether a compile of other text than a document's own (a completion's placeholder text)
    /// is wanted.
    pub(crate) fn probe_pending(&self) -> bool {
        matches!(*self.compile_pending.borrow(), Some((_, Some(_))))
    }

    /// Whether the answer just made came from a compile of older text, which it forgets.
    pub(crate) fn take_stale(&self) -> bool {
        self.stale_used.replace(false)
    }

    /// Runs the `[project] entry` files that could build `uri` but have not been run (or were
    /// changed since), once each, so their recorded facts decide which program `uri` is in
    /// instead of a scan of their text. A run that fails is not repeated until the
    /// metaprogram, what it loads or `jacket.toml` changes.
    fn run_unrecorded_builds(&self, uri: &DocumentUri, files: &BTreeMap<PathBuf, Arc<[u8]>>) {
        let environment = &self.environment;

        if !self.trusted() {
            return;
        }

        let pending = self.unrecorded_builds(uri);

        if pending.is_empty() {
            return;
        }

        if !self.may_compile() {
            self.builds_skipped.set(true);
            return;
        }

        let buffers: semantic::Buffers = Arc::new(files.clone());

        for (entry, hash) in pending {
            self.index.borrow_mut().probed.insert(entry.clone(), hash);
            let dirs = self.import_dirs(&entry);
            let mut cache = self.semantic.borrow_mut();

            if cache
                .analyze(environment, &entry, &dirs, buffers.clone())
                .is_none()
            {
                return;
            }

            self.sync_builds(&cache);
            drop(cache);

            // The compile is kept for a few programs only, and indexing takes each program's
            // diagnostics and lints from its compile. Taken here, from this one, indexing finds the
            // program done and does not compile it again.
            if self.snapshot_due(&entry)
                && !jaic::interrupt::fired()
                && self.snapshot_program(&entry)
            {
                self.lint_beside(&entry);
            }

            // The request waits for the compile of the program `uri` is in, which the next
            // probes would push out if it were not the one they push out last: the others go
            // first.
            let own = self.key(environment, Path::new(uri.path()));
            let builds_uri = self
                .index
                .borrow()
                .builds
                .get(&entry)
                .is_some_and(|facts| facts.sources.contains_key(&own));

            if !builds_uri {
                self.semantic.borrow_mut().mark_idle(&entry);
            }
        }
    }

    /// Hands what the build metaprograms did (`Cache::recorded`) to discovery, which then finds
    /// the files and module folders they really added; what was worked out before is dropped.
    pub(crate) fn sync_builds(&self, cache: &semantic::Cache) {
        if cache.recorded_version == self.synced_builds.get() {
            return;
        }

        self.synced_builds.set(cache.recorded_version);
        let mut index = self.index.borrow_mut();

        index.record_builds(cache.recorded.clone());
        self.inputs.borrow_mut().clear();
    }

    /// Like `with_semantic` for a question about `byte` of `uri`, `query` given the offset in
    /// the text the answer comes from, and the answer the `DocMap` from that text to `text`
    /// (none unless requests may not compile: then an older compile answers, if `byte` is
    /// outside what was edited since). When the program's compile skipped that code (an
    /// `#if OS == ...` branch, or a file only another target loads) and has no answer,
    /// compiles for the other targets are asked in `OTHER_TARGETS` order, the first that
    /// checked it answering.
    pub(crate) fn with_semantic_at<T>(
        &self,
        uri: &DocumentUri,
        text: &str,
        byte: usize,
        query: impl Fn(&mut semantic::Analysis, &Path, usize) -> Option<T>,
    ) -> Option<(T, semantic::DocMap)> {
        if !self.may_compile() {
            return self.on_older_compile(uri, text, |a, path, shift| {
                let at = shift.to_compile(byte, crate::semantic::Bias::Outside)?;
                Some((query(a, path, at)?, shift.clone()))
            });
        }

        let found = self.compiled_at(uri, text, byte, |a, path| query(a, path, byte))?;
        Some((found, semantic::DocMap::none()))
    }

    /// Runs `query` on the compile of `uri`'s program that answers for `text` exactly, else on
    /// the last one made, with the `DocMap` from its text to `text`; none is compiled and the
    /// text is queued for `warm_pending`. Answers made from an older compile mark themselves
    /// with `take_stale`. While the program's only compile is out for its lints, nothing: the
    /// request is answered again once it is back.
    pub(crate) fn on_older_compile<T>(
        &self,
        uri: &DocumentUri,
        text: &str,
        query: impl FnOnce(&mut semantic::Analysis, &Path, &semantic::DocMap) -> Option<T>,
    ) -> Option<T> {
        let environment = &self.environment;
        let (files, root, dirs) = self.compile_inputs(uri, text)?;
        let path = Path::new(uri.path());
        let mut cache = self.semantic.borrow_mut();

        cache.recall_exact(environment, &root, &dirs, &files);

        if let Some(exact) = cache.cached(environment, &root, &dirs, &files) {
            exact.focus(path);
            return query(exact, path, &semantic::DocMap::none());
        }

        self.want_compile(uri, text);

        // Lints that had not started give the analysis back at once, and it answers now. Lints
        // that had are asked to give way, and the request is answered again once it is back.
        if cache.latest(&root, &dirs).is_none() && cache.wait_for_lent(&root, &dirs) {
            return None;
        }

        let analysis = cache.latest(&root, &dirs)?;
        let old = analysis.text(path)?;
        let shift = semantic::DocMap::between(old.as_bytes(), text.as_bytes());

        analysis.focus(path);
        query(analysis, path, &shift)
    }

    /// Whether some compile of `uri`'s program is kept, of whatever text: what an answer
    /// can be made from while a newer one is made.
    pub(crate) fn holds_older_compile(&self, uri: &DocumentUri) -> bool {
        let Ok(doc) = self.document(uri) else {
            return false;
        };
        let Some((_, root, dirs)) = self.compile_inputs(uri, &doc.text) else {
            return false;
        };

        self.semantic.borrow_mut().latest(&root, &dirs).is_some()
    }

    /// Whether the cache holds a compile of `uri`'s program as it stands now (all open
    /// documents as they are), without compiling it.
    pub(crate) fn holds_compile(&self, uri: &DocumentUri) -> bool {
        let environment = &self.environment;
        let Ok(doc) = self.document(uri) else {
            return false;
        };
        let Some((files, root, dirs)) = self.compile_inputs(uri, &doc.text) else {
            return false;
        };

        self.semantic
            .borrow_mut()
            .holds(environment, &root, &dirs, &files)
    }

    /// Like `with_semantic` for a query that asks about no offset of `text`, so the last
    /// compile answers when none fits `text` and requests may not compile.
    pub(crate) fn with_semantic_or_older<T>(
        &self,
        uri: &DocumentUri,
        text: &str,
        query: impl FnOnce(&mut semantic::Analysis, &Path) -> Option<T>,
    ) -> Option<T> {
        if self.may_compile() {
            self.with_semantic(uri, text, query)
        } else {
            self.on_older_compile(uri, text, |a, path, _| query(a, path))
        }
    }

    fn compiled_at<T>(
        &self,
        uri: &DocumentUri,
        text: &str,
        byte: usize,
        query: impl Fn(&mut semantic::Analysis, &Path) -> Option<T>,
    ) -> Option<T> {
        let environment = &self.environment;
        let (files, root, dirs) = self.compile_inputs(uri, text)?;
        let path = Path::new(uri.path());
        let mut cache = self.semantic.borrow_mut();
        let analysis = cache.analyze(environment, &root, &dirs, files.clone())?;

        analysis.focus(path);
        let first = query(analysis, path);

        self.sync_builds(&cache);

        if let Some(found) = first {
            return Some(found);
        }

        let analysis = cache.analyze(environment, &root, &dirs, files.clone())?;
        let skipped = analysis.skipped(path, byte);

        if !skipped && !analysis.in_unrun_branch(path, byte) {
            return None;
        }

        // Another entry that includes the file may check what this one skips (code behind a
        // constant that entry sets).
        for sibling in self.sibling_roots(uri) {
            let sibling_dirs = self.import_dirs(&sibling);
            let Some(analysis) = cache.analyze(environment, &sibling, &sibling_dirs, files.clone())
            else {
                continue;
            };

            analysis.focus(path);

            if let Some(found) = query(analysis, path) {
                return Some(found);
            }
        }

        if !skipped {
            return None;
        }

        let own = (environment.options)(&root).os;
        let mut unreached = self.unreached.borrow_mut();

        if unreached.0 != self.generation.get() {
            *unreached = (self.generation.get(), BTreeMap::default());
        }

        // Always in the same order, so the answer does not depend on which target answered
        // an earlier question: code several targets check is described as the first sees it.
        let order: Vec<jaic::target::TargetOs> = semantic::OTHER_TARGETS
            .into_iter()
            .filter(|&os| {
                os != own
                    && !unreached
                        .1
                        .get(&(path.to_path_buf(), os as u8))
                        .is_some_and(|spans| spans.iter().any(|&(a, b)| a <= byte && byte <= b))
            })
            .collect();

        for os in order {
            let analysis = cache.analyze_for(environment, &root, &dirs, files.clone(), Some(os))?;

            analysis.focus(path);

            if let Some(span) = analysis.skipped_span(path, byte) {
                unreached
                    .1
                    .entry((path.to_path_buf(), os as u8))
                    .or_default()
                    .push(span);
            } else {
                return query(analysis, path);
            }
        }

        None
    }

    /// Like `with_semantic`, but on a compile that already exists and knows the first `at` bytes
    /// of `uri` as they are in `text` (the other open files unchanged), so it never compiles.
    /// `None` when no compile fits.
    pub(crate) fn with_compiled_before<T>(
        &self,
        uri: &DocumentUri,
        text: &str,
        at: usize,
        query: impl FnOnce(&mut semantic::Analysis, &Path) -> Option<T>,
    ) -> Option<T> {
        let environment = &self.environment;
        let (files, root, dirs) = self.compile_inputs(uri, text)?;
        let mut cache = self.semantic.borrow_mut();
        let path = Path::new(uri.path());
        let analysis = cache.compiled_before(
            environment,
            &root,
            &dirs,
            files,
            path,
            &text.as_bytes()[..at],
        )?;

        query(analysis, path)
    }
}

/// Compiles are allowed while it lives (see `Session::background`).
pub(crate) struct Background<'a>(&'a Session);

impl Drop for Background<'_> {
    fn drop(&mut self) {
        self.0.background.set(self.0.background.get() - 1);
    }
}

/// Why a semantic check was not made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unchecked {
    /// Requests may not compile and no compile is kept; `warm_pending` will make one.
    Deferred,
    /// The compile was stopped by newer input or did not complete.
    Failed,
}
