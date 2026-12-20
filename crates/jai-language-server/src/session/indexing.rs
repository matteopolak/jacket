//! Build project analyses from their entries before individual documents need them.
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::rc::Rc;

use super::Session;
use crate::semantic;

/// How far indexing has got: `(finished, total)` entries, then programs whose diagnostics
/// are taken again.
#[derive(Clone, Copy, Default)]
pub(super) struct IndexCounts {
    semantic: (usize, usize),
    diagnostics: (usize, usize),
}

/// Which of the workspace's programs are checked while nobody asks about them (a program an
/// open file is in is checked for it either way).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Indexing {
    /// Every program, tests included.
    All,
    /// Every program but the tests.
    #[default]
    Programs,
    /// None: only what the open files need.
    Open,
}

impl Indexing {
    pub const ALL: [Self; 3] = [Self::All, Self::Programs, Self::Open];

    /// The name a setting or a stored choice spells it with.
    pub fn name(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Programs => "programs",
            Self::Open => "open",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|i| i.name() == name)
    }

    fn checks(self, entry: &PathBuf, tests: &BTreeSet<PathBuf>) -> bool {
        match self {
            Self::All => true,
            Self::Programs => !tests.contains(entry),
            Self::Open => false,
        }
    }
}

/// The workspace's entry programs, with what they were worked out from.
#[derive(Default)]
pub(super) struct EntryMemo {
    key: Option<(u64, u64, Vec<PathBuf>)>,
    entries: Rc<BTreeSet<PathBuf>>,
    /// Those of them that are test programs.
    tests: Rc<BTreeSet<PathBuf>>,
    /// How many times they were worked out (see `Session::entry_scans`).
    scans: u64,
    /// The files their programs reach (`Sources::reached_files`), `None` when that is not
    /// known, with what it was worked out from. A file's answer needs all of them, so it is
    /// not worked out per file.
    reached: Option<(Key, Option<Rc<BTreeSet<PathBuf>>>)>,
    /// How many times they were worked out (see `Session::reach_scans`).
    reach_scans: u64,
    /// Whether each project file is unreached, as of the key.
    unreached: Option<(Key, jaic::fxhash::HashMap<PathBuf, bool>)>,
}

/// What the entries and what they reach are worked out from: the generation of the documents,
/// the index's epoch and the workspace folders.
type Key = (u64, u64, Vec<PathBuf>);

#[derive(Default)]
pub(super) struct WorkspaceIndex {
    generation: Option<u64>,
    entries: Vec<PathBuf>,
    next: usize,
}

/// Whether the last check of `entry` still stands: its build facts are current, or it left none
/// (a compile with errors) and what it read has not changed (`unbuilt`).
fn checked(
    index: &crate::auto_import::Index,
    unbuilt: &BTreeMap<PathBuf, crate::semantic::Reads>,
    entry: &PathBuf,
) -> bool {
    unbuilt.contains_key(entry)
        || (index.builds.contains_key(entry) && !index.stale_source_graphs.contains_key(entry))
}

impl Session {
    /// The programs the workspace is made of: the entries of the workspace folders and of the
    /// open documents' projects (`Sources::workspace_entries`). Worked out again only when
    /// what it reads changed: the generation (open documents, edits, notified file changes),
    /// the index's epoch (disk changes, build facts recorded by a compile) or the folders. A
    /// file changed on disk without a notification is noticed when one of those moves.
    pub(crate) fn workspace_entry_set(
        &self,
        env: &crate::semantic::Environment,
    ) -> Rc<BTreeSet<PathBuf>> {
        let key = self.memo_key();
        let mut memo = self.entries.borrow_mut();

        if memo.key.as_ref() == Some(&key) {
            return memo.entries.clone();
        }

        let _named = jaic::progress::work("finding the workspace's programs");
        let sources = self.sources(env);
        let open = self
            .documents
            .keys()
            .map(|u| PathBuf::from(u.path()))
            .collect::<Vec<_>>();
        let (entries, tests) =
            sources.workspace_entries(&mut self.index.borrow_mut(), &self.workspace_folders, &open);

        memo.scans += 1;
        memo.entries = Rc::new(entries);
        memo.tests = Rc::new(tests);
        // Working them out reads `epoch`: take it again, as the walk can have recorded edits.
        memo.key = Some((key.0, self.index.borrow().epoch(), key.2));
        memo.entries.clone()
    }

    fn memo_key(&self) -> Key {
        (
            self.shape_generation.get(),
            self.index.borrow().epoch(),
            self.workspace_folders.clone(),
        )
    }

    /// The files the programs of `entries` reach, or `None` when that is not known (see
    /// `Sources::reached_files`). Worked out again only when what it reads changed, like the
    /// entries themselves, not once for each file asked about.
    pub(crate) fn reached_files(
        &self,
        env: &crate::semantic::Environment,
        entries: &BTreeSet<PathBuf>,
    ) -> Option<Rc<BTreeSet<PathBuf>>> {
        let key = self.memo_key();

        if let Some((seen, reached)) = &self.entries.borrow().reached
            && *seen == key
        {
            return reached.clone();
        }

        let _named = jaic::progress::work("finding the files the programs load");
        let sources = self.sources(env);
        let reached = sources
            .reached_files(
                &mut self.index.borrow_mut(),
                entries,
                &self.workspace_folders,
            )
            .map(Rc::new);
        let mut memo = self.entries.borrow_mut();

        memo.reach_scans += 1;
        // Working them out reads `epoch`: take it again, as the walk can have recorded edits.
        memo.reached = Some(((key.0, self.index.borrow().epoch(), key.2), reached.clone()));
        reached
    }

    /// The remembered answer for `path`, else what `work` finds, remembered until what the
    /// answers depend on changes.
    pub(crate) fn remembered_unreached(
        &self,
        path: &std::path::Path,
        work: impl FnOnce() -> bool,
    ) -> bool {
        let key = self.memo_key();

        if let Some((seen, verdicts)) = &self.entries.borrow().unreached
            && *seen == key
            && let Some(&verdict) = verdicts.get(path)
        {
            return verdict;
        }

        let verdict = work();
        let key = self.memo_key();
        let mut memo = self.entries.borrow_mut();

        match &mut memo.unreached {
            Some((seen, verdicts)) if *seen == key => {
                verdicts.insert(path.to_path_buf(), verdict);
            }
            slot => *slot = Some((key, [(path.to_path_buf(), verdict)].into_iter().collect())),
        }

        verdict
    }

    /// How many times `reached_files` worked the reached files out rather than reusing them.
    pub fn reach_scans(&self) -> u64 {
        self.entries.borrow().reach_scans
    }

    /// Whether the workspace's program `entry` is checked while nobody asks about it: it is
    /// not unloaded, and the user loaded it or `indexing` takes it in.
    pub(crate) fn checks_entry(&self, env: &crate::semantic::Environment, entry: &PathBuf) -> bool {
        if self.unloaded.contains(entry) {
            return false;
        }

        if self.loaded.contains(entry)
            || self.indexing == Indexing::All
            || self.holds_open_document(env, entry)
        {
            return true;
        }

        self.workspace_entry_set(env);
        self.indexing.checks(entry, &self.entries.borrow().tests)
    }

    /// Whether an open document is the program `entry` or one of the files its last check read:
    /// the program is checked for it whatever `indexing` is.
    pub(super) fn holds_open_document(
        &self,
        env: &crate::semantic::Environment,
        entry: &PathBuf,
    ) -> bool {
        let index = self.index.borrow();
        let sources = index.builds.get(entry).map(|facts| &facts.sources);

        self.documents.keys().any(|uri| {
            let path = self.key(env, std::path::Path::new(uri.path()));

            path == *entry || sources.is_some_and(|sources| sources.contains_key(&path))
        })
    }

    /// How many times `workspace_entry_set` worked the entries out rather than reusing them.
    pub fn entry_scans(&self) -> u64 {
        self.entries.borrow().scans
    }

    /// `(finished, total)` entries indexed, each compiled with its diagnostics taken from the
    /// same compile; once all are, the programs whose diagnostics went stale since, taken
    /// again. `(0, 0)` until a step has run.
    pub fn indexing_counts(&self) -> (usize, usize) {
        let IndexCounts {
            semantic,
            diagnostics,
        } = self.index_counts.get();

        if semantic.0 < semantic.1 || diagnostics.1 == 0 {
            semantic
        } else {
            diagnostics
        }
    }

    /// How many programs the progress counts: those finished, the one under way, and those an
    /// earlier check made bodies for. A candidate with no such record may turn out not to be a
    /// program (a file another program's build loads), and is counted only when its turn comes.
    fn counted(&self, state: &WorkspaceIndex) -> usize {
        let known = self.body_counts();

        if known.is_empty() {
            return state.entries.len();
        }

        state
            .entries
            .iter()
            .enumerate()
            .filter(|(at, entry)| *at <= state.next || known.contains_key(*entry))
            .count()
    }

    /// Whether the entries indexed are in the diagnostics stage (the lints and the diagnostics
    /// of the programs compiled), whose counts `indexing_counts` then gives.
    pub fn indexing_diagnostics(&self) -> bool {
        let IndexCounts {
            semantic,
            diagnostics,
        } = self.index_counts.get();

        !(semantic.0 < semantic.1 || diagnostics.1 == 0)
    }

    /// Whether no program's size is known from an earlier check: the first index of a
    /// workspace, which has no history to be quick by.
    pub fn index_is_cold(&self) -> bool {
        self.body_counts().is_empty()
    }

    fn body_counts_file(&self) -> Option<PathBuf> {
        self.index_store.as_ref().map(|dir| dir.join("bodies"))
    }

    /// How many bodies each program's last check made: kept in the index store, `program`, a
    /// tab, the count, one line each.
    fn body_counts(&self) -> BTreeMap<PathBuf, u32> {
        let mut kept = self.body_counts.borrow_mut();

        kept.get_or_insert_with(|| {
            let text = self
                .body_counts_file()
                .and_then(|file| std::fs::read_to_string(file).ok())
                .unwrap_or_default();

            text.lines()
                .filter_map(|line| {
                    let (count, program) = line.split_once('\t')?;

                    Some((PathBuf::from(program), count.parse().ok()?))
                })
                .collect()
        })
        .clone()
    }

    /// Notes that checking `program` made `count` bodies, for the next time it is indexed.
    fn keep_body_count(&self, program: &std::path::Path, count: u32) {
        let mut counts = self.body_counts();

        counts.insert(program.to_path_buf(), count);

        if let Some(file) = self.body_counts_file() {
            let text: String = counts
                .iter()
                .map(|(program, count)| format!("{count}\t{}\n", program.display()))
                .collect();

            if let Some(dir) = file.parent() {
                let _ = std::fs::create_dir_all(dir);
            }

            let _ = std::fs::write(file, text);
        }

        *self.body_counts.borrow_mut() = Some(counts);
    }

    /// Forget the counts when indexing finishes, so the next run starts from zero.
    pub fn reset_indexing_counts(&self) {
        self.index_counts.set(IndexCounts::default());
        jaic::progress::reset_observed();
    }

    pub(super) fn record_diagnostic_counts(&self, counts: (usize, usize)) {
        let mut all = self.index_counts.get();

        all.semantic.0 = all.semantic.1;
        all.diagnostics = counts;
        self.index_counts.set(all);
    }

    /// Whether indexing is over: the workspace's files are scanned, every program found is
    /// checked and has its lints, and no compile or lint waits on a worker. It stays true until
    /// something changes the project or its documents.
    pub fn indexing_finished(&self) -> bool {
        !self.scanning()
            && !self.parsing()
            && !self.indexing_pending()
            && !self.closed_lints_pending()
            && !self.compiles_waiting()
            && !self.lints_in_hand()
    }

    /// Whether workspace entries still need indexing for the current source snapshot.
    pub fn indexing_pending(&self) -> bool {
        // Working it out reads the documents: while one is parsed, the last answer stands.
        if self.parsing() {
            return self.indexing_was.get();
        }

        let pending = self.semantic_indexing_pending() || self.workspace_diagnostics_pending();

        self.indexing_was.set(pending);
        pending
    }

    fn semantic_indexing_pending(&self) -> bool {
        let env = &self.environment;

        if !self.trusted() || self.workspace_folders.is_empty() && self.documents.is_empty() {
            return false;
        }

        // Which entries there are is known once the workspace's files are scanned.
        if self.scanning() {
            return true;
        }

        let generation = self.generation.get();
        let state = self.workspace_index.borrow();

        if state.generation == Some(generation) && state.next == state.entries.len() {
            return false;
        }

        let done: jaic::fxhash::HashSet<PathBuf> = if state.generation == Some(generation) {
            state.entries[..state.next].iter().cloned().collect()
        } else {
            jaic::fxhash::HashSet::default()
        };

        drop(state);
        let entries = self.checked_entries(env);
        let index = self.index.borrow();
        let unbuilt = self.checked_unbuilt.borrow();
        let pending = entries.iter().any(|entry| {
            !done.contains(entry)
                && (!checked(&index, &unbuilt, entry) || self.snapshot_waits(entry))
        });

        if !pending {
            *self.workspace_index.borrow_mut() = WorkspaceIndex {
                generation: Some(generation),
                next: entries.len(),
                entries: self.ranked(&entries),
            };
        }

        pending
    }

    /// Index one entry, including the child workspaces its build metaprogram creates.
    /// Returns `(finished entries, total entries)`; newer input leaves this entry pending.
    /// A native transport calls this while idle, then checks its input again.
    pub fn index_workspace(&self) -> Option<(usize, usize)> {
        // Published once indexing ends, with the rest.
        self.take_lints_back();

        if !self.semantic_indexing_pending() {
            return self.index_workspace_diagnostics();
        }

        let counts = self.index_workspace_entry()?;
        let mut all = self.index_counts.get();

        all.semantic = counts;
        self.index_counts.set(all);
        Some(counts)
    }

    fn index_workspace_entry(&self) -> Option<(usize, usize)> {
        self.indexing_held.set(false);
        let env = &self.environment;
        let generation = self.generation.get();
        let entries = self.checked_entries(env);

        if self.workspace_index.borrow().generation != Some(generation) {
            *self.workspace_index.borrow_mut() = WorkspaceIndex {
                generation: Some(generation),
                entries: self.ranked(&entries),
                next: 0,
            };
        }

        // The programs the edit left as they were are not visited: with many programs most
        // of their compiles are gone from the cache, so each visit would compile one again.
        {
            let index = self.index.borrow();
            let unbuilt = self.checked_unbuilt.borrow();
            let mut state = self.workspace_index.borrow_mut();
            let skipped = state.entries[state.next..]
                .iter()
                .take_while(|entry| checked(&index, &unbuilt, entry) && !self.snapshot_waits(entry))
                .count();

            state.next += skipped;
        }

        let root = self
            .workspace_index
            .borrow()
            .entries
            .get(self.workspace_index.borrow().next)
            .cloned();

        if let Some(root) = root {
            if !entries.contains(&root) {
                let mut state = self.workspace_index.borrow_mut();

                state.next += 1;

                return Some((state.next, self.counted(&state)));
            }

            let dirs = self.import_dirs(&root);
            let handed = self.handed_over();

            // The files the programs load are known from a scan before the compile reads them:
            // the progress shows the files read out of them.
            if let Some(reached) = self.reached_files(env, &entries) {
                jaic::progress::expect_files(u32::try_from(reached.len()).unwrap_or(u32::MAX));
            }

            // The lints of the entry before are made on a worker with its compile lent. This
            // entry's compile may be made meanwhile when memory allows, but its own lints
            // wait for those: its compile is kept, not started again, once they are done.
            {
                let mut cache = self.semantic.borrow_mut();

                if cache.spare_lent()
                    && (cache.has_kept(env, &root, &dirs, self.open_buffers())
                        || !cache.room_beside_lent())
                {
                    let state = self.workspace_index.borrow();

                    self.indexing_held.set(true);

                    return Some((state.next, self.counted(&state)));
                }
            }

            jaic::progress::expect_procedures(
                self.body_counts().get(&root).copied().unwrap_or_default(),
            );
            {
                let mut mark = self.body_mark.borrow_mut();

                if mark.as_ref().is_none_or(|(program, _)| *program != root) {
                    *mark = Some((root.clone(), jaic::progress::snapshot().procedures));
                }
            }

            jaic::interrupt::arm();
            self.at_priority(semantic::Priority::Idle, || {
                let compiled = {
                    let _background = self.background();
                    let mut cache = self.semantic.borrow_mut();
                    let compiled = cache
                        .analyze(env, &root, &dirs, self.open_buffers())
                        .is_some();

                    self.sync_builds(&cache);

                    // A program with errors leaves no facts: what it read says when it needs
                    // another check.
                    if compiled
                        && !jaic::interrupt::fired()
                        && !checked(&self.index.borrow(), &BTreeMap::new(), &root)
                        && let Some(reads) = cache.reads_of(&root)
                    {
                        self.checked_unbuilt
                            .borrow_mut()
                            .insert(root.clone(), reads);
                    }

                    compiled
                };

                // The entry's diagnostics are taken from the same compile before the next
                // entry's compile can push it out, so it is compiled once.
                if compiled && !jaic::interrupt::fired() && self.snapshot_due(&root) {
                    self.snapshot_program(&root);
                }
            });

            // Until its compile is back from the workers, the entry stays next.
            if !jaic::interrupt::disarm() && self.handed_over() == handed {
                let mark = self.body_mark.borrow_mut().take();

                if let Some((_, before)) = mark.filter(|(program, _)| *program == root) {
                    let made = jaic::progress::snapshot().procedures.saturating_sub(before);

                    if made > 0 {
                        self.keep_body_count(&root, made);
                    }
                }

                self.workspace_index.borrow_mut().next += 1;
                self.lint_beside(&root);
            }
        }

        let state = self.workspace_index.borrow();
        Some((state.next, self.counted(&state)))
    }

    /// The programs in the order they are indexed: those an open document belongs to first (by
    /// the sources their last check read, or the entry itself), then the cheaper ones, by how
    /// many sources their last check read, so a huge program does not hold up the count; programs
    /// not checked yet keep their place among the cheap ones.
    fn ranked(&self, entries: &BTreeSet<PathBuf>) -> Vec<PathBuf> {
        let env = &self.environment;
        let open: BTreeSet<PathBuf> = self
            .documents
            .keys()
            .map(|uri| self.key(env, std::path::Path::new(uri.path())))
            .collect();
        let index = self.index.borrow();
        let mut ranked: Vec<PathBuf> = entries.iter().cloned().collect();

        ranked.sort_by_key(|entry| {
            let facts = index.builds.get(entry);
            let holds_open = open.contains(entry)
                || facts.is_some_and(|f| f.sources.keys().any(|path| open.contains(path)));

            (!holds_open, facts.map_or(0, |f| f.sources.len()))
        });
        ranked
    }

    /// Runs `f` with what it asks of the workers at `priority`: below the compiles an open
    /// document waits on, as nobody waits for indexing or for the lints of closed files.
    pub(super) fn at_priority<T>(&self, priority: semantic::Priority, f: impl FnOnce() -> T) -> T {
        let was = self.semantic.borrow_mut().set_priority(priority);
        let out = f();

        self.semantic.borrow_mut().set_priority(was);
        out
    }
}
