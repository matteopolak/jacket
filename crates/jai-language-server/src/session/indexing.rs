//! Build project analyses from their entries before individual documents need them.
//!
//! The language server checks source files in their enclosing program, including files loaded by other sources and programs created by a build metaprogram. Opening a fragment first must give it the same context as opening the entry first.
//!
//! ## Entries, graphs and diagnostics
//!
//! Project entries come from `[project] entry` in `jacket.toml`, or the existing inferred entry names (`build.jai`, `first.jai`, `main.jai`, `src/main.jai`, `module.jai`). The server indexes entries while idle, recording the actual sources, generated strings and import directories supplied by their metaprograms. Each entry's compiler checks its inclusion graph. The recorded graph includes imports, `#import,file`, and child workspaces; lexical load closures remain separate because imported names have different visibility. Inferred entries already included by an earlier entry are not checked again as standalone programs. Explicit configured entries remain independent.
//!
//! A build metaprogram's recorded import folders are the ones it added beyond those it was handed (`jacket.toml`'s `import-path` among them), so a build file that passes its own workspace's `import_path` on to the program it creates keeps them on every run. An included file uses that recorded program context. Unrecorded inferred entries are probed too, so a file can find its enclosing metaprogram before any other source is open. New build edges invalidate cached loader graphs. Changed loader files are rescanned before a cached graph is used, including when a removed load is restored. Entry selection starts from the requested file, so open loaders cannot change its project context. Source stamps and filesystem dependencies validate recorded graphs after changes. Opening or closing unchanged disk text preserves analyses and discovery caches, including when a preview tab closes one file while opening another. Closing a compiled buffer reuses its analysis only when its former bytes match disk; discarding unsaved edits still requires checking. Buffer edits retain older analyses for responsive requests, while disk notifications invalidate affected analyses. Directory enumeration records dependencies and includes virtual open files. Interrupted indexing leaves the entry pending. Opening a buffer whose exact bytes already have recorded editor facts reuses the indexed analysis, including facts in child workspaces. Newly opened sources without those facts still require checking. Reading an unopened source uses the compiler's replacement decoding for invalid UTF-8, so opening the file cannot change whether a load is considered present. An edit to a file's text stales only the programs that read that text: one that merely tested the file exists, or listed a folder it lies in, is kept (`Reads::reads_content`), as are its workspace diagnostics. Files appearing or going away, and buffers over files that are not on disk, still stale every program that listed a folder they lie in (`Reads::concerns`).
//!
//! After discovering the graph, the server checks diagnostics for every included workspace file, including closed files. Lints run in batches per program and configuration so interprocedural summaries are shared. Each compile holds one program-wide `jailint::ProgramSummaries`, which the editor's lint of an open file and the batch both use, so the summaries are built once per compile. A file included by several programs shows the union of what each program reports for it. A finding is not labelled with the entry it came from: the message is the same defect whichever program finds it, so a finding every program makes shows once (equal range, severity, code, message and notes), and one only some programs make still shows, because that program really fails. An open file is checked under every entry that reaches it (`Session::sibling_roots`), also when an edit has thrown its snapshot away; hover, definition and the other requests answer from the first such entry (`Session::project_root`), so they stay the same while diagnostics cover all of them.
//!
//! A project file that no entry reaches is in no program. The server cannot type check it in any context, so open or closed it reports only its syntax diagnostics (and unreadable `#load`s) and an information diagnostic (`not-in-program`, source `jaic`) on the first line saying so, instead of errors for names a loader might declare. Opening the file does not change what is reported; hover and navigation still answer from a check of the file on its own. "Reaches" means the file is in an entry's `#load` closure, in a project module the entry imports, named by `#import,file` or `#import,dir`, or recorded by a build metaprogram. The note appears only once every entry has been run (an untrusted workspace, or an entry that has not finished indexing, says nothing), only for files under the project's base folder, a file is a build metaprogram when it calls `add_build_file` at all (a path computed at run time counts), and the note is decided after the check that runs the metaprograms, and never in a workspace with no entry. A test file is an entry of its own, as `jacket test` builds it: a `.jai` file directly in `tests/` or `tests/compile_fail/`, or anywhere below `tests/` that ends with expected output (`//= stdout`, `//= stderr` or `//= exit CODE`), in a folder `[test] paths` names (the project folder when it names none; `jacket_config::test_roots::is_root`, `jaic::test_notes::test_program_root`, added in `Sources::workspace_entries`). It gets the same import folders, so a library's tests can `#import` it by name (`modules.rs`). Other files below `tests/` are part of a program only when a test loads them. It goes away when a `#load` or entry change makes the file reachable. The set is cached in `session/workspace_diagnostics.rs` and recomputed when the program graph, `jacket.toml` or a file no program holds changes (`Sources::unreached_files` in `auto_import/programs.rs`). Completed snapshots serve workspace diagnostic pulls or push publications, keep explorer warnings when files close, and let a newly opened matching buffer reuse diagnostics immediately. Edits invalidate affected snapshots; interrupted batches never publish partial results. Indexing remains active until this diagnostics pass finishes.
//!
//! The native transport uses standard `window/workDoneProgress/create` and `$/progress` messages. It waits for the client's token acknowledgement, then sends a begin notification before checking. The title is `jailsp`. Begin and each report carry a message saying what the compiler is doing (`parsing 212/480 files`, `checking 3,410/9,800 procedures`, `running #run build() (first.jai:18)`, `compiling workspace 2 (focus, from build)`), with ` (program 3/17)` after it when there are several programs, and a `percentage` when the work can be measured. The percentage is the finished programs plus how far the current one is, out of all programs. Compiling the programs is four fifths of the run and their lints and diagnostics the last fifth (`checking lints`, `collecting diagnostics`). A program's share is a fifth for files read out of the files its loads reach (counted by a scan before the compile) and the rest for procedure bodies checked out of the number its last check made, kept in the index store (`bodies`). A program never checked before has no such number, so its bodies are not measured and the bar waits for the count; the message still says what happens. A candidate program with no kept count is counted only when its turn comes, as it may be a file another program's build loads. The first index of a workspace shows progress after a tenth of the usual delay. The compiler keeps these as counters (`jaic::progress::observe`: relaxed atomics, one load per hook when nobody observes) and the transport samples them; nothing in the compile waits for it. When compile-time code runs the percentage is left out, not repeated or parked at 0%. The percentage and the finished count never go back within one begin/end, even when a build metaprogram adds entries or queues more bodies; the total shown may grow. Reports are sent at most ten a second, and the stdio loop wakes at that rate during compiles on workers so the message keeps up. Nothing is sent before the work has run for half a second, so a quick reindex after an edit shows no progress; an end is sent whenever a begin was, and the `progress` field of `jai/programs` (the VS Code status bar) waits the same time. Before the first step finishes the message is `indexing` and the percentage is left out. The indicator disappears when project checks finish. Publishing cached diagnostics or summarizing code lenses does not start the indexing indicator. VS Code and Neovim can display these through their LSP progress integration. Clients that do not support work-done progress keep receiving normal language features.
//!
//! ## Where the code lives
//!
//! `session/indexing.rs` schedules entries, and `session/workspace_diagnostics.rs` caches whole-program diagnostic batches. `auto_import/programs.rs` selects their owning program, and `session/compile.rs` records build facts. Keep compiler-recorded edges authoritative and invalidate derived loader graphs when those edges change.
//!
//! Lifetime lint queries memoize shared temporary-value paths by value and depth; write-summary propagation, the lifetime CFG build and the lifetime dataflow check for interruption so edits can stop the diagnostics batch. The batch hands each file's lints to the analysis cache as soon as that file is done (`jailint::lint_each`), so a batch that an edit interrupted skips the files it finished and repeats only the shared summaries and the unfinished files.
//!
//! `protocol/progress.rs` owns the progress lifecycle and the monotonic percentage; `Session::indexing_counts` combines the counts that `index_workspace` and `index_workspace_diagnostics` record; `main.rs` flushes its begin notification before starting idle work. Progress must not block requests while indexing is interrupted by new input. Feature refreshes are sent when indexing completes, rather than after each attempted or interrupted step: a refresh response is itself input and must not restart the same unfinished work. Checks already completed for code lenses also satisfy indexing. Background workspace diagnostic polls and server-request acknowledgements wait for ongoing checks; interactive messages interrupt them. Framing happens on the input thread so partial frames cannot cause repeated restarts. The native transport registers cancellations for the queued batch, then flushes each reply as it finishes; an expensive diagnostic request cannot hold back hints and tokens already answered earlier in that batch.
//!
//! Member completion first uses receiver types from the indexed program. A placeholder compile is needed only when that context is missing. Known built-in types and members have no source definition and do not trigger cross-target searches for one. Public type-alias signatures are resolved before module completion so their kind is stable.
//!
//! The entry set (`Session::workspace_entry_set`) is memoized on the session generation, the index epoch (disk changes and newly recorded build facts) and the workspace folders, so progress checks and idle work do not re-walk the open files' projects. A file changed on disk without a notification is noticed when one of those moves; `tests/entry_traversals.rs` bounds the walks.
//!
//! Use the graph audit to check every included repository file in several open orders.
//!
//! ## Configuring entries
//!
//! ```toml
//! [project]
//! entry = ["first.jai"]
//! import-path = ["modules"]
//! ```
//! A folder holding `module.jai` is a module: its files, and everything they `#load`, are never inferred entries, whatever their names, so a module's `build.jai` is checked as part of the programs that use the module. Test programs in a `tests/` folder stay test programs.
//!
//! Explicit entries override inference. Existing compile-time budgets and workspace trust settings still apply. The checker has no executable output backend; indexing follows build metaprograms without linking their output.
//!
//! ## Components used
//!
//! `jaic::project`, the shared lint compiler and sandbox, the semantic analysis cache, workspace build observers, and the client's standard LSP work-done progress support.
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
