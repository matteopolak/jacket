//! The cache of finished analyses.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jaic::ide::lint_compile::CheckLimits;
use jaic::source::{FileId, Span};
use jaic::target::TargetOs;

use self::body_edit::{BodyEdit, body_edit};
use self::inputs::{Inputs, TextHashes, hash, quick_key, unaffected};
use self::workers::Workers;
use super::compile::{Compiled, Mode};
use super::jobs::{Job, Priority};
use super::parses::parses;
use super::{
    ALTERNATES, Analysis, Buffers, BuildFacts, CACHED, Environment, SMALL_COST, SMALL_KEPT,
    SyntaxOf,
};

mod body_edit;
mod inputs;
mod workers;

/// What a session's compiles cost (`Cache::work`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CompileWork {
    /// Compiles started.
    pub started: usize,
    /// Of those, stopped before they finished (for newer input) or failed to start.
    pub interrupted: usize,
    /// Finished compiles kept now.
    pub kept: usize,
    /// Seconds in every compile.
    pub seconds: f64,
    /// Seconds in the interrupted ones: work thrown away.
    pub interrupted_seconds: f64,
    /// Seconds the workers spent making lints in a lent compile.
    pub lint_seconds: f64,
    /// Compiles handed to a worker as another one made the lints of a program.
    pub beside_lints: usize,
    /// Procedure bodies replaced in kept compiles: the work an edit inside one body costs, which
    /// does not depend on the machine's speed.
    pub bodies: usize,
}

/// What one compile did, in the order they finished (`Cache::log`).
#[derive(Clone, Debug, PartialEq)]
pub struct CompileRecord {
    /// The program's entry file.
    pub root: PathBuf,
    /// A whole program compiled, or the one procedure body of a kept compile that an edit
    /// replaced.
    pub kind: CompileKind,
    /// The files the compile read, the library's included (for a body, the edited file).
    pub files: Vec<PathBuf>,
    /// Seconds the compile took (0 for a body).
    pub seconds: f64,
}

/// What a program's compile has read (see `Session::files_read`).
#[derive(Clone, Debug, PartialEq)]
pub struct ProgramReads {
    /// The program's entry file.
    pub root: PathBuf,
    /// The files whose text it read.
    pub files: Vec<PathBuf>,
    /// The folders it listed.
    pub dirs: Vec<PathBuf>,
}

/// How much of a program a compile covered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompileKind {
    Program,
    Body,
}

pub(crate) struct Cache {
    entries: Vec<Analysis>,
    /// Compiles taken out of `entries` and not freed yet: dropping a large one takes tens of
    /// milliseconds, which should not delay the check that replaces it. `free_retired` drops
    /// them when the server is idle, and the next compile does when it never got to.
    retired: Vec<Analysis>,
    /// Canonical forms of the paths asked about, by requests and by every compile (their file
    /// systems share it), so the file system is not asked again; `forget_paths` empties it.
    canonical: Arc<jaic::paths::CanonCache>,
    /// The hashes of the texts the inputs were keyed by (`TextHashes`).
    text_hashes: TextHashes,
    /// The parses made ahead of the texts with a syntax error, by key of the text, newest last:
    /// the body a replacement reads is taken from the one of its text.
    edit_parses: Vec<((u64, usize), jaic::ide::EditParse)>,
    /// Tells the compiles' file systems when the standard library changed (`StdlibWatch`).
    pub(crate) stdlib: Arc<super::overlay::StdlibWatch>,
    /// Programs compiled so far.
    compiles: usize,
    /// What the compiles so far cost, interrupted ones included (`stats`).
    work: CompileWork,
    /// Every compile that finished, and every body replaced in a kept one, since the session
    /// began (`Session::compile_log`).
    log: Vec<CompileRecord>,
    /// Parsed files compiles share: most files are the same from one compile to the next.
    /// Every session on a thread shares one (`shared_parses`).
    parses: jaic::parser::SharedParseReuse,
    /// Workspace trust is withheld: compiles run no compile-time code (see
    /// `IdeFacts::untrusted`). Survives `reset`; change it with `set_trusted`.
    untrusted: bool,
    /// Leave unobservable library bodies unchecked (see `compile::Mode`); change it with
    /// `set_defer_library_bodies`.
    defer_library_bodies: bool,
    /// What bounds a compile's compile-time code (the client's settings); change it with
    /// `set_limits`.
    limits: CheckLimits,
    /// The last good run of each build metaprogram (by its canonical root path). A run that
    /// fails or runs out of budget leaves these alone.
    pub(crate) recorded: BTreeMap<PathBuf, BuildFacts>,
    /// Moves on whenever `recorded` changes.
    pub(crate) recorded_version: u64,
    /// Limits the compiles since the last `take_limit_hits` ran into.
    limit_hits: Vec<super::queries::LimitHit>,
    /// The threads that compile, and what they have in hand; `None` compiles on the thread
    /// that asks (`use_workers`).
    workers: Option<Workers>,
    /// How soon the compiles asked for now are wanted (`set_priority`).
    priority: Priority,
    /// A request is being answered (`set_answering`): an analysis it needs that is lent for
    /// lints comes back for it, and the lints go on later.
    answering: bool,
    /// The request being answered asks for diagnostics, which need the lints anyway
    /// (`set_patient`): lints already stopped once for another request run on for it.
    patient: bool,
    /// The keys of analyses whose lints a request stopped once: a request for diagnostics does
    /// not stop them again, or ones that keep coming would starve them (`recall_lend`).
    lints_stopped: Vec<u64>,
    /// Which closed files every compile makes the syntax diagnostics of (`set_syntax`).
    syntax: Option<SyntaxOf>,
    /// Compiles handed to the workers (or found already there) so far: a caller that sees it
    /// move knows what it asked for is on its way (`handed_over`).
    handed: u64,
    /// Of those, the ones that check the program: not an analysis lent for its lints, which
    /// comes back at once (`checking`).
    checking: u64,
    /// Compiles made on a worker for `compile_detached`, by inputs key and whether library
    /// bodies were checked, newest last, until the caller that asked takes them.
    aside: Vec<(u64, bool, Analysis)>,
    /// Programs whose analysis came back from lints nobody waits for, until `take_linted`.
    linted: Vec<PathBuf>,
}

/// Where a compile's analysis goes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Keep {
    /// Among the kept ones, for every request.
    Cache,
    /// Aside, for the one caller that asked (`compile_detached`).
    Aside,
}

/// What becomes of a compile's result, worked out when it starts.
struct Started {
    inputs: Inputs,
    given: Buffers,
    root: PathBuf,
    dirs: Vec<PathBuf>,
    os: Option<TargetOs>,
    /// Where its metaprogram's run is recorded (`Cache::recorded`).
    record_as: PathBuf,
    /// Its number among the compiles.
    number: usize,
    keep: Keep,
    /// Library bodies nothing observes were left unchecked (`Mode::defer_library_bodies`).
    defers: bool,
    /// Something waits for it (`Priority::Urgent`): kept pinned (see `Analysis::pinned`).
    pin: bool,
    /// Nobody waits for it (see `Analysis::idle`).
    idle: bool,
}

impl Default for Cache {
    fn default() -> Self {
        Cache {
            entries: Vec::new(),
            retired: Vec::new(),
            canonical: Arc::default(),
            text_hashes: TextHashes::default(),
            edit_parses: Vec::new(),
            stdlib: Arc::default(),
            compiles: 0,
            work: CompileWork::default(),
            log: Vec::new(),
            parses: shared_parses(),
            untrusted: false,
            defer_library_bodies: true,
            limits: CheckLimits::default(),
            recorded: BTreeMap::new(),
            recorded_version: 0,
            limit_hits: Vec::new(),
            workers: None,
            priority: Priority::Urgent,
            answering: false,
            patient: false,
            lints_stopped: Vec::new(),
            syntax: None,
            handed: 0,
            checking: 0,
            aside: Vec::new(),
            linted: Vec::new(),
        }
    }
}

/// The parses of this thread's sessions. A kept parse is only taken for the very same text
/// under the same path and file id, and a tree is never changed after parsing, so a session
/// gets what it would have parsed itself; the stdlib is then parsed once for all of them
/// instead of once per session.
fn shared_parses() -> jaic::parser::SharedParseReuse {
    thread_local! {
        static PARSES: jaic::parser::SharedParseReuse = jaic::parser::SharedParseReuse::default();
    }
    PARSES.with(Clone::clone)
}

impl Cache {
    /// Tells the cache the hash of an open document's text, so a compile keyed by it does not
    /// read the text through again.
    pub(crate) fn note_text_hash(&mut self, text: &Arc<[u8]>, hash: u64) {
        self.text_hashes.note(text, hash);
    }

    /// Whether compiles leave unobservable library bodies unchecked. A change drops every
    /// compile kept, which were made under the other setting.
    pub(crate) fn set_defer_library_bodies(&mut self, on: bool) {
        if self.defer_library_bodies != on {
            *self = Self {
                defer_library_bodies: on,
                ..self.emptied()
            };
        }
    }

    /// A cache with this one's settings and workers and nothing else: no compile kept, and
    /// those under way stopped.
    fn emptied(&mut self) -> Self {
        let mut workers = self.workers.take();

        if let Some(workers) = &mut workers {
            workers.stop_all();
        }

        // Workers hold this watch: keep it, in a new state, rather than leave them a stale one.
        self.stdlib.reset();

        Self {
            log: std::mem::take(&mut self.log),
            stdlib: self.stdlib.clone(),
            untrusted: self.untrusted,
            defer_library_bodies: self.defer_library_bodies,
            limits: self.limits,
            workers,
            priority: self.priority,
            syntax: self.syntax.clone(),
            ..Self::default()
        }
    }

    /// Drop every compile, kept or under way; the settings and what the build metaprograms
    /// recorded stay (the recording counts as new, for discovery to take in again).
    pub(crate) fn reset(&mut self) {
        let recorded = std::mem::take(&mut self.recorded);
        let recorded_version = self.recorded_version + 1;

        *self = Self {
            recorded,
            recorded_version,
            ..self.emptied()
        };
    }

    /// Which closed files every compile from now on makes the syntax diagnostics of beside it
    /// (see `Analysis::closed_syntax`).
    pub(crate) fn set_syntax(&mut self, syntax: SyntaxOf) {
        self.syntax = Some(syntax);
    }

    /// The workspace's folders, the closed files under which compiles make the syntax
    /// diagnostics of (see `set_syntax`).
    pub(crate) fn set_syntax_folders(&mut self, folders: Vec<PathBuf>) {
        if let Some(syntax) = &mut self.syntax {
            *syntax = SyntaxOf {
                folders,
                ..SyntaxOf::new(syntax.limits)
            };
        }
    }

    /// The priority of the compiles asked for from now on; returns the one before.
    pub(crate) fn set_priority(&mut self, priority: Priority) -> Priority {
        std::mem::replace(&mut self.priority, priority)
    }

    /// Whether a request is being answered from now on; returns what it was before.
    pub(crate) fn set_answering(&mut self, answering: bool) -> bool {
        std::mem::replace(&mut self.answering, answering)
    }

    /// Whether the request being answered waits for lints rather than stopping those a request
    /// already stopped once; returns what it was before.
    pub(crate) fn set_patient(&mut self, patient: bool) -> bool {
        std::mem::replace(&mut self.patient, patient)
    }

    /// Moves each time a compile is asked of the workers, so a caller can tell that what it
    /// asked for was handed over rather than not wanted.
    pub(crate) fn handed_over(&self) -> u64 {
        self.handed
    }

    /// Moves each time a check of a program is asked of the workers (see `checking`).
    pub(crate) fn checking(&self) -> u64 {
        self.checking
    }

    /// Room may be made by dropping any compile again (see `Analysis::pinned`).
    pub(crate) fn unpin(&mut self) {
        for entry in &mut self.entries {
            entry.pinned = false;
        }
    }

    /// Whether compiles are made on worker threads (see `use_workers`).
    pub(crate) fn on_workers(&self) -> bool {
        self.workers.is_some()
    }

    /// Library bodies the kept compiles left unchecked, and how many of those something later
    /// asked for (the lints, compile-time code).
    pub(crate) fn library_body_counts(&self) -> (u64, u64) {
        self.entries.iter().fold((0, 0), |(d, p), a| {
            (
                d + a.compiler.pr.deferred_bodies,
                p + a.compiler.pr.promoted_bodies,
            )
        })
    }

    /// Whether compile-time code may run. A change drops every compile kept, which were made
    /// under the other setting.
    pub(crate) fn set_trusted(&mut self, trusted: bool) {
        if self.untrusted != trusted {
            return;
        }

        *self = Self {
            untrusted: !trusted,
            ..self.emptied()
        };
    }

    /// The limits compiles run under. A change drops every compile kept: its errors and its
    /// stopping point were those of the other limits.
    pub(crate) fn set_limits(&mut self, limits: CheckLimits) {
        if self.limits != limits {
            self.forget_compiles();
            self.limits = limits;
        }
    }

    /// The limits compiles ran into since the last call.
    pub(crate) fn take_limit_hits(&mut self) -> Vec<super::queries::LimitHit> {
        std::mem::take(&mut self.limit_hits)
    }

    pub(crate) fn trusted(&self) -> bool {
        !self.untrusted
    }

    /// What the kept compiles that read `path` saw in it (`Reads::stamp_of`).
    pub(crate) fn stamps_of(&self, path: &Path) -> Vec<Option<u64>> {
        self.entries
            .iter()
            .filter_map(|a| {
                let reads = a.reads.borrow();

                reads.reads_content(path).then(|| reads.stamp_of(path))
            })
            .collect()
    }

    /// What the newest kept check of the program `root` read.
    pub(crate) fn reads_of(&self, root: &Path) -> Option<super::Reads> {
        self.entries
            .iter()
            .rev()
            .find(|a| a.root == root && a.os.is_none())
            .map(|a| a.reads.borrow().clone())
    }

    /// Programs compiled so far, and compiles alive now.
    pub(crate) fn counts(&self) -> (usize, usize) {
        (self.compiles, self.entries.len())
    }

    /// The compiles so far: how many started, how many were stopped for newer input, and the
    /// seconds spent in each kind (for `jai/stats` and the startup benchmark).
    pub(crate) fn work(&self) -> CompileWork {
        CompileWork {
            started: self.compiles,
            kept: self.entries.len(),
            bodies: self
                .log
                .iter()
                .filter(|record| record.kind == CompileKind::Body)
                .count(),
            ..self.work
        }
    }

    /// The compiles that finished so far, oldest first.
    /// The files each kept compile has read so far, queries since the compile included.
    pub(crate) fn files_read(&self) -> Vec<ProgramReads> {
        self.entries
            .iter()
            .map(|a| {
                let reads = a.reads_snapshot();

                ProgramReads {
                    root: a.root.clone(),
                    files: reads.content_read().map(Path::to_path_buf).collect(),
                    dirs: reads.listed_dirs().map(Path::to_path_buf).collect(),
                }
            })
            .collect()
    }

    pub(crate) fn log(&self) -> &[CompileRecord] {
        &self.log
    }

    /// Compiles taken out of the cache and waiting to be freed (`free_retired`).
    pub(crate) fn retired(&self) -> usize {
        self.retired.len()
    }

    /// Free the compiles taken out of the cache. Called when the server is idle, so that the
    /// publication of a check does not wait for the compile it replaced to be dropped; with
    /// workers, they are dropped on a thread of their own.
    pub(crate) fn free_retired(&mut self) {
        let retired = std::mem::take(&mut self.retired);

        if let Some(workers) = &self.workers {
            workers.free(retired);
        }
    }

    /// Take the compiles `gone` picks (by position and compile) out of `entries`, to be freed
    /// later.
    fn retire(&mut self, mut gone: impl FnMut(usize, &Analysis) -> bool) {
        let mut at = 0;
        let (out, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.entries)
            .into_iter()
            .partition(|a| {
                at += 1;
                gone(at - 1, a)
            });

        self.entries = kept;
        self.retired.extend(out);
    }

    /// Files appeared or went away: canonical paths are asked for again.
    pub(crate) fn forget_paths(&mut self) {
        self.canonical.clear();
    }

    /// Disk or buffer contents changed; opening identical disk text does not call this.
    pub(crate) fn invalidate(&mut self, path: &Path, topology: bool) {
        // A file that appeared or went away matters to the compiles that asked about it or
        // listed a folder above it.
        self.retire(|_, a| {
            let reads = a.reads.borrow();

            if topology {
                reads.concerns(path)
            } else {
                reads.reads_content(path)
            }
        });

        if let Some(workers) = &mut self.workers {
            workers.changed(path, topology);
        }
    }

    /// Drop every compile, kept or under way (answers they were made without have arrived);
    /// recorded build runs stay.
    pub(crate) fn forget_compiles(&mut self) {
        self.retire(|_, _| true);

        if let Some(workers) = &mut self.workers {
            workers.stop_all();
        }
    }

    /// Drop the compiles of the program `root`, kept or under way.
    pub(crate) fn forget_program(&mut self, root: &Path) {
        self.retire(|_, a| a.root == root);

        if let Some(workers) = &mut self.workers {
            workers.stop_program(root);
        }
    }

    /// Drop the lints found so far (their settings changed); the compiles stay, but those lent
    /// for their lints go.
    pub(crate) fn forget_lints(&mut self) {
        if let Some(workers) = &mut self.workers {
            workers.drop_lends();
        }

        for entry in &mut self.entries {
            entry.lints.clear();

            for other in &mut entry.others {
                other.lints.clear();
            }
        }
    }

    /// Drop compiles until one fewer than `CACHED` is left, not counting up to `SMALL_KEPT`
    /// small ones. The one kept is the newest that checked of `root` (what completion falls
    /// back to while its text does not parse), else the costliest that checked (a project's
    /// compile, not a stray file's that takes milliseconds to redo) that a request asked for,
    /// else the newest. Of the others, those made for work nobody waits for go first. A compile
    /// for another target makes room only among the other targets' (the oldest goes, and the
    /// program's own compiles stay), so asking about a skipped branch does not cost the
    /// program's own compile. Large compiles for other targets share the `CACHED` budget with
    /// the program's own, so a large program is not held in memory once per target.
    fn make_room(&mut self, os: Option<TargetOs>, root: &Path) {
        let small = |a: &Analysis| a.cost <= SMALL_COST;
        // Large compiles alive, whatever their target: at most `CACHED` of them, the one
        // about to be built included.
        let large_alive = |entries: &[Analysis]| entries.iter().filter(|a| !small(a)).count();
        let oldest_large_alternate = |entries: &[Analysis]| {
            entries
                .iter()
                .position(|a| a.os.is_some() && !small(a) && !a.pinned)
        };

        if os.is_some() {
            // The oldest compile for another target goes; the newest stays, so hovers that go
            // back and forth between a Windows and a Linux branch do not recompile each time
            // (unless the program is large enough that two would not fit).
            loop {
                let alternates = self.entries.iter().filter(|a| a.os.is_some()).count();
                let victim = if alternates >= ALTERNATES {
                    self.entries
                        .iter()
                        .position(|a| a.os.is_some() && !a.pinned)
                } else if large_alive(&self.entries) >= CACHED {
                    oldest_large_alternate(&self.entries)
                } else {
                    None
                };
                let Some(victim) = victim else {
                    return;
                };

                self.retire(|at, _| at == victim);
            }
        }

        // Another target's large compile makes way for the program's own.
        while large_alive(&self.entries) >= CACHED {
            let Some(victim) = oldest_large_alternate(&self.entries) else {
                break;
            };

            self.retire(|at, _| at == victim);
        }

        loop {
            let (light, heavy): (Vec<usize>, Vec<usize>) = (0..self.entries.len())
                .filter(|&i| self.entries[i].os.is_none())
                .partition(|&i| small(&self.entries[i]));
            let over_light = light.len() > SMALL_KEPT;

            if heavy.len() + light.len().saturating_sub(SMALL_KEPT) < CACHED {
                break;
            }

            let own = |a: &Analysis| a.usable && a.os.is_none();
            let keep = self
                .entries
                .iter()
                .rposition(|a| own(a) && a.root == root)
                .or_else(|| {
                    (0..self.entries.len())
                        .filter(|&i| own(&self.entries[i]))
                        .max_by_key(|&i| (!self.entries[i].idle, self.entries[i].cost))
                })
                .or_else(|| self.entries.iter().rposition(|a| a.os.is_none()));
            // The oldest of the kind there are too many of goes first.
            let class = if over_light {
                &light
            } else {
                &heavy
            };
            let free = |i: usize| Some(i) != keep && !self.entries[i].pinned;
            let victim = class
                .iter()
                .copied()
                .find(|&i| free(i) && self.entries[i].idle)
                .or_else(|| class.iter().copied().find(|&i| free(i)))
                .or_else(|| {
                    (0..self.entries.len()).find(|&i| free(i) && self.entries[i].os.is_none())
                });
            // Everything else is pinned: room is made once it is not.
            let Some(victim) =
                victim.or_else(|| (!self.entries.iter().any(|a| a.pinned)).then_some(0))
            else {
                break;
            };

            self.retire(|at, _| at == victim);
        }
    }

    /// A compile of `root` that already knows the code before `prefix.len()` of `path`: the
    /// other open files are as they were compiled and `path` starts with `prefix` (what is
    /// typed after that point is not in its facts, and does not need to be). Completion uses it
    /// instead of compiling again for every keystroke; the names declared by edits since that
    /// compile show up once the next one has run.
    pub(crate) fn compiled_before(
        &mut self,
        env: &Environment,
        root: &Path,
        dirs: &[PathBuf],
        files: Buffers,
        path: &Path,
        prefix: &[u8],
    ) -> Option<&mut Analysis> {
        let canonical: BTreeMap<PathBuf, Arc<[u8]>> = files
            .iter()
            .map(|(p, t)| (self.canonical.identity(&*env.fs, p), t.clone()))
            .collect();
        let path = self.canonical.identity(&*env.fs, path);
        let at = self.entries.iter().rposition(|a| {
            a.usable
                && a.os.is_none()
                && a.root == root
                && a.dirs == dirs
                && a.files.len() == canonical.len()
                && a.files.iter().all(|(p, bytes)| match canonical.get(p) {
                    Some(new) if *p == path => bytes.starts_with(prefix) && new.starts_with(prefix),
                    Some(new) => bytes == new,
                    None => false,
                })
        })?;
        let analysis = &mut self.entries[at];

        analysis.focus(&path);
        Some(analysis)
    }

    /// The analysis of `root` with `files` open: a kept one, one whose edited body was replaced
    /// in it (see `Cache::replace_body`), or compiled now.
    pub(crate) fn analyze(
        &mut self,
        env: &Environment,
        root: &Path,
        dirs: &[PathBuf],
        files: Buffers,
    ) -> Option<&mut Analysis> {
        self.analyze_for(env, root, dirs, files, None)
    }

    /// Like `analyze`, compiled for `os` instead of the environment's target when it is `Some`.
    pub(crate) fn analyze_for(
        &mut self,
        env: &Environment,
        root: &Path,
        dirs: &[PathBuf],
        files: Buffers,
        os: Option<TargetOs>,
    ) -> Option<&mut Analysis> {
        self.recall_spare(root, dirs, os);

        let at = match self.lookup(env, root, dirs, &files, os, true) {
            Ok(at) => at,
            // One body edited: replaced in the kept compile, which answers through
            // `Analysis::at` and `Analysis::doc_span` from then on.
            Err(inputs) => {
                // The program's last compile is out on a worker making its lints: this edit is
                // made in it once it is back.
                if os.is_none() && self.recall_for_edit(root, dirs, inputs.key) {
                    return None;
                }

                let replaced = os
                    .is_none()
                    .then(|| self.replace_body(root, dirs, &files, &inputs))
                    .flatten();

                if let Some(at) = replaced {
                    at
                } else {
                    let analysis = self.compile_new(env, root, dirs, files, inputs, os)?;

                    self.entries.push(analysis);
                    self.entries.len() - 1
                }
            }
        };
        let mut entry = self.entries.remove(at);

        entry.idle &= self.priority != Priority::Urgent;
        self.entries.push(entry);
        self.entries.last_mut()
    }

    /// A new compile of `root` with `files`, making room for it among the kept ones. With
    /// workers it is handed to them: `None` now, and `collect` keeps it once it is done.
    fn compile_new(
        &mut self,
        env: &Environment,
        root: &Path,
        dirs: &[PathBuf],
        files: Buffers,
        inputs: Inputs,
        os: Option<TargetOs>,
    ) -> Option<Analysis> {
        // A worker works out whether it takes the older compiles' place (`Compiled::parses`):
        // parsing the text to see is no work for this thread.
        if self.workers.is_some() {
            let (job, started) = self.start(env, root, dirs, files, inputs, os, Keep::Cache);

            self.hand_over(job, started);

            return None;
        }

        let replaces = parses(&inputs.files);
        let (job, started) = self.start(env, root, dirs, files, inputs, os, Keep::Cache);

        // Idle time did not come between the edits: what was retired then goes now,
        // rather than piling up beside the compile this one makes.
        self.free_retired();

        // Made here, the older compile goes now instead of staying alive through the whole
        // new one, unless the check may be stopped (see `jaic::interrupt`): stopping must not
        // cost the requests that come next a compile.
        if replaces && !jaic::interrupt::armed() {
            self.retire(|_, a| a.root == root && a.dirs == dirs && a.os == os);
        }

        self.make_room(os, root);
        let analysis = self.run(job, started)?;

        if replaces {
            self.retire(|_, a| a.root == root && a.dirs == dirs && a.os == os);
        }

        Some(analysis)
    }

    /// A kept analysis of `root` with `files` open, if one answers for them, without compiling
    /// and without making it the most recently used.
    pub(crate) fn cached(
        &mut self,
        env: &Environment,
        root: &Path,
        dirs: &[PathBuf],
        files: &Buffers,
    ) -> Option<&mut Analysis> {
        let at = self.lookup(env, root, dirs, files, None, false).ok()?;
        Some(&mut self.entries[at])
    }

    /// Whether a kept analysis answers for `files`, without compiling.
    pub(crate) fn holds(
        &mut self,
        env: &Environment,
        root: &Path,
        dirs: &[PathBuf],
        files: &Buffers,
    ) -> bool {
        self.lookup(env, root, dirs, files, None, false).is_ok()
    }

    /// The kept analysis of `root` that was used last, whatever text it compiled: an answer
    /// from it is about older text, for the caller to move to the text now.
    /// Whether a compile of `root` for the environment's target is kept.
    pub(crate) fn keeps(&self, root: &Path, dirs: &[PathBuf]) -> bool {
        self.entries
            .iter()
            .any(|a| a.os.is_none() && a.root == root && a.dirs == dirs)
    }

    pub(crate) fn latest(&mut self, root: &Path, dirs: &[PathBuf]) -> Option<&mut Analysis> {
        let at = self
            .entries
            .iter()
            .rposition(|a| a.usable && a.os.is_none() && a.root == root && a.dirs == dirs)?;

        Some(&mut self.entries[at])
    }

    /// An analysis of `root` that the cache does not keep, for work beside the editor's (the
    /// workspace's polymorph summaries): the compile the open document's requests use stays,
    /// with the one that checked it last, and room is made among the others only.
    /// With workers it is compiled on one: `None` until it is done, and then the same call
    /// takes it.
    pub(crate) fn compile_detached(
        &mut self,
        env: &Environment,
        root: &Path,
        dirs: &[PathBuf],
        files: Buffers,
    ) -> Option<Analysis> {
        let inputs = self.inputs(env, root, dirs, &files, None);

        if self.workers.is_some() {
            let defers = self.defer_library_bodies;

            if let Some(at) = self
                .aside
                .iter()
                .position(|(key, d, _)| *key == inputs.key && *d == defers)
            {
                return Some(self.aside.remove(at).2);
            }

            let (job, started) = self.start(env, root, dirs, files, inputs, None, Keep::Aside);

            self.hand_over(job, started);

            return None;
        }

        if let Some(active) = self.entries.iter().rposition(|a| a.os.is_none()) {
            let root = self.entries[active].root.clone();
            let checked = self
                .entries
                .iter()
                .rposition(|a| a.usable && a.os.is_none() && a.root == root);

            self.retire(|at, a| a.os.is_none() && at != active && Some(at) != checked);
        }

        let (job, started) = self.start(env, root, dirs, files, inputs, None, Keep::Aside);

        self.run(job, started)
    }

    /// `compile_detached` with every library body checked, as the program's compile-time code
    /// then runs everything it reaches (what the editor check leaves unchecked it never runs).
    /// For the questions only that answers, such as who read a note.
    pub(crate) fn compile_detached_unskipped(
        &mut self,
        env: &Environment,
        root: &Path,
        dirs: &[PathBuf],
        files: Buffers,
    ) -> Option<Analysis> {
        let was = std::mem::replace(&mut self.defer_library_bodies, false);
        let analysis = self.compile_detached(env, root, dirs, files);

        self.defer_library_bodies = was;
        analysis
    }

    /// The findings in the generated source with this text, from the newest compile of a
    /// program that made it. An older compile kept beside a newer one of the same program does
    /// not count: its text is gone from the program.
    pub(crate) fn generated_findings(&mut self, text: &str) -> Option<Vec<super::CheckFinding>> {
        let mut seen = Vec::new();

        self.entries.iter_mut().rev().find_map(|analysis| {
            if analysis.os.is_some() || seen.contains(&analysis.root) {
                return None;
            }

            seen.push(analysis.root.clone());
            analysis.generated_findings(text)
        })
    }

    /// Whether any compile is kept at all, so a text found in none of them is gone rather than
    /// not yet compiled.
    pub(crate) fn has_compiles(&self) -> bool {
        !self.entries.is_empty()
    }

    /// The canonical texts and keys of a compile's inputs.
    fn inputs(
        &mut self,
        env: &Environment,
        root: &Path,
        dirs: &[PathBuf],
        given: &Buffers,
        os: Option<TargetOs>,
    ) -> Inputs {
        let files: BTreeMap<PathBuf, Arc<[u8]>> = given
            .iter()
            .map(|(p, t)| {
                let canonical = self.canonical.identity(&*env.fs, p);
                (canonical, t.clone())
            })
            .collect();

        Inputs {
            quick: quick_key(root, dirs, given, os),
            key: hash(root, dirs, &files, os, &mut self.text_hashes),
            files,
        }
    }

    /// Where a kept analysis answers for these inputs, else the inputs worked out for a new
    /// compile. When `remember`, the analysis found takes the inputs as its own.
    fn lookup(
        &mut self,
        env: &Environment,
        root: &Path,
        dirs: &[PathBuf],
        given: &Buffers,
        os: Option<TargetOs>,
        remember: bool,
    ) -> Result<usize, Inputs> {
        // The same buffers as last time (the session hands out its inputs again until a
        // document changes): no need to hash megabytes of text to know it is the same program.
        let quick = quick_key(root, dirs, given, os);

        if let Some(at) = self
            .entries
            .iter()
            .position(|a| a.quick.as_ref().is_some_and(|(k, _)| *k == quick))
        {
            return Ok(at);
        }

        let inputs = self.inputs(env, root, dirs, given, os);
        // The very same texts, or texts that differ only in files the compile never read: a
        // buffer it did not load (another program's file) is not one of its inputs.
        let at = self
            .entries
            .iter()
            .position(|a| a.key == inputs.key)
            .or_else(|| {
                self.entries.iter().rposition(|a| {
                    a.os == os
                        && a.root == root
                        && a.dirs == dirs
                        && unaffected(a, &inputs.files, &*env.fs)
                })
            });
        let Some(at) = at else {
            return Err(inputs);
        };

        if remember {
            let entry = &mut self.entries[at];

            entry.quick = Some((inputs.quick, given.clone()));

            if entry.key != inputs.key {
                entry.key = inputs.key;
                entry.files = inputs.files;
            }
        }

        Ok(at)
    }

    /// Keeps `parse`, made ahead of the text with `key`, for a body of it to be replaced from.
    pub(crate) fn offer_edit_parse(&mut self, key: (u64, usize), parse: jaic::ide::EditParse) {
        const KEPT: usize = 4;

        self.edit_parses.retain(|(kept, _)| *kept != key);
        self.edit_parses.push((key, parse));

        if self.edit_parses.len() > KEPT {
            self.edit_parses.remove(0);
        }
    }

    /// The parse made ahead of `text`, once.
    fn take_edit_parse(&mut self, text: &str) -> Option<jaic::ide::EditParse> {
        if self.edit_parses.is_empty() {
            return None;
        }

        let key = super::text_key(text);
        let at = self.edit_parses.iter().position(|(kept, _)| *kept == key)?;

        Some(self.edit_parses.remove(at).1)
    }

    /// Make a kept compile of `root` answer for `inputs` by replacing the one procedure body
    /// they edited, and where it is now: the newest whose text differs from `inputs` in one
    /// body that `Compiler::ide_replace_body` takes (a newer compile of a completion's trial
    /// text may differ outside any body). Otherwise `None` and nothing is changed.
    fn replace_body(
        &mut self,
        root: &Path,
        dirs: &[PathBuf],
        given: &Buffers,
        inputs: &Inputs,
    ) -> Option<usize> {
        let (
            at,
            BodyEdit {
                id,
                block,
                block_now,
                growth,
                new_text,
                mut edits,
            },
        ) = (0..self.entries.len()).rev().find_map(|at| {
            let a = &self.entries[at];
            let kept = a.os.is_none()
                && a.root == root
                && a.dirs == dirs
                && a.usable
                // Stopped before it was done: facts are missing that an edit might need.
                && (!a.errors.is_empty() || a.complete);

            Some((at, kept.then(|| body_edit(a, inputs)).flatten()?))
        })?;
        let ahead = self.take_edit_parse(&new_text);
        let entry = &mut self.entries[at];
        let segment = FileId(entry.compiler.src.sources.len() as u32);
        // Cut off half way, the body would stay half checked in a compile that is kept.
        let replaced = match jaic::interrupt::shielded(|| {
            entry
                .compiler
                .ide_replace_body_with(id, &new_text, block_now.0..block_now.1, ahead)
        }) {
            Ok(replaced) => replaced,
            // The compile took in part of the new body: it answers for neither text.
            Err(refused) => {
                if refused.changed_compile() {
                    self.entries.remove(at);
                }

                return None;
            }
        };

        edits.map.replace(block_now, growth, segment);
        edits.text = new_text;
        entry.edits = Some(edits);
        // The old body's errors go, wherever they lie: one it made in a library's compile-time
        // code stays with that code otherwise.
        entry.errors.retain(|e| {
            let in_block =
                e.span.file == block.file && block.start <= e.span.start && e.span.end <= block.end;
            let taken_back = (replaced.taken_back.iter())
                .any(|old| old.span == e.span && old.message == e.message);

            !(in_block || taken_back)
        });

        // A body that fails because of a declaration elsewhere (a constant it uses that does not
        // resolve) returns that declaration's error too, which the entry already holds: a check
        // of the program reports it once.
        for error in replaced.errors {
            let known = entry
                .errors
                .iter()
                .any(|e| e.span == error.span && e.message == error.message);

            if !known {
                entry.errors.push(error);
            }
        }

        entry.enriched = None;
        entry.lints.clear();
        entry.complete = entry.errors.is_empty();
        entry.key = inputs.key;
        entry.files = inputs.files.clone();
        entry.quick = Some((inputs.quick, given.clone()));
        let record = CompileRecord {
            root: root.to_path_buf(),
            kind: CompileKind::Body,
            files: block_path(&entry.compiler, block.file)
                .into_iter()
                .collect(),
            seconds: 0.0,
        };

        self.log.push(record);
        Some(at)
    }

    /// The compile of `root` with `inputs`, counted, and what becomes of its result.
    #[expect(clippy::too_many_arguments, reason = "the parts of one compile")]
    fn start(
        &mut self,
        env: &Environment,
        root: &Path,
        dirs: &[PathBuf],
        given: Buffers,
        inputs: Inputs,
        os: Option<TargetOs>,
        keep: Keep,
    ) -> (Job, Started) {
        self.compiles += 1;
        let record_as = self.canonical.identity(&*env.fs, root);
        // Folders a past run of this metaprogram added are not handed back to it: it adds
        // them again if it still does, and a removed `import_path` line must disappear.
        let past = self.recorded.get(&record_as);
        let given_dirs = dirs
            .iter()
            .filter(|d| !past.is_some_and(|f| f.programs.iter().any(|p| p.import_dirs.contains(d))))
            .cloned()
            .collect();
        let job = Job {
            env: env.clone(),
            root: root.to_path_buf(),
            dirs: given_dirs,
            files: inputs.files.clone(),
            os,
            parses: self.parses.clone(),
            canonical: Arc::clone(&self.canonical),
            stdlib: Arc::clone(&self.stdlib),
            mode: Mode {
                untrusted: self.untrusted,
                defer_library_bodies: self.defer_library_bodies,
                limits: self.limits,
            },
            syntax: self.syntax.clone(),
        };
        let started = Started {
            inputs,
            given,
            root: root.to_path_buf(),
            dirs: dirs.to_vec(),
            os,
            record_as,
            number: self.compiles,
            keep,
            defers: self.defer_library_bodies,
            pin: self.priority == Priority::Urgent,
            idle: self.priority != Priority::Urgent,
        };

        (job, started)
    }

    /// Runs the compile on this thread.
    fn run(&mut self, job: Job, started: Started) -> Option<Analysis> {
        let began = jaic::platform::Stopwatch::start();
        let compiled = job.compile();

        self.finish(started, compiled, began.elapsed().as_secs_f64())
    }

    /// The analysis of a compile that ended (`None`: stopped), counted, with its
    /// metaprogram's run recorded.
    fn finish(
        &mut self,
        started: Started,
        compiled: Option<Compiled>,
        seconds: f64,
    ) -> Option<Analysis> {
        let Started {
            inputs:
                Inputs {
                    quick,
                    key,
                    files,
                },
            given,
            root,
            dirs,
            os,
            record_as,
            number,
            idle,
            ..
        } = started;

        self.work.seconds += seconds;

        let Some(Compiled {
            compiler,
            errors,
            others,
            facts,
            stopped,
            reads,
            closed_syntax,
            calls,
            parses: _,
        }) = compiled
        else {
            self.work.interrupted += 1;
            self.work.interrupted_seconds += seconds;

            return None;
        };

        // Another target's compile says nothing new about what the metaprogram did.
        if let Some(mut facts) = facts.filter(|_| os.is_none()) {
            facts.checked = number;

            if self.recorded.get(&record_as) != Some(&facts) {
                self.recorded.insert(record_as, facts);
                self.recorded_version += 1;
            }
        }

        self.limit_hits
            .extend(super::queries::limit_hits(&compiler, &errors));
        let cost = std::iter::once(&compiler)
            .chain(others.iter().map(|p| &p.compiler))
            .flat_map(|c| {
                (0..c.src.sources.len() as u32).map(|f| c.src.sources.get(FileId(f)).text.len())
            })
            .sum();

        self.log.push(CompileRecord {
            root: root.clone(),
            kind: CompileKind::Program,
            files: std::iter::once(&compiler)
                .chain(others.iter().map(|p| &p.compiler))
                .flat_map(|c| {
                    (0..c.src.sources.len() as u32).filter_map(|f| {
                        c.src
                            .sources
                            .get(FileId(f))
                            .path
                            .as_file()
                            .map(Path::to_path_buf)
                    })
                })
                .collect(),
            seconds,
        });

        let usable = errors.is_empty()
            || compiler
                .ed
                .facts()
                .is_some_and(|ide| !ide.scopes.is_empty());

        Some(Analysis {
            compiler,
            entry: Some(root.clone()),
            key,
            quick: Some((quick, given)),
            os,
            root,
            dirs,
            files,
            reads,
            usable,
            cost,
            complete: errors.is_empty() && !stopped,
            errors,
            lints: BTreeMap::new(),
            closed_syntax,
            calls,
            summaries: jailint::ProgramSummaries::new(),
            enriched: None,
            found: RefCell::default(),
            others: others.into_iter().map(Into::into).collect(),
            edits: None,
            pinned: false,
            idle,
        })
    }
}

/// Make an analysis whose bodies were replaced (see `Cache::replace_body`) read as a fresh
/// compile of the text now: the compile's spans of the edited file move to the text
/// (`Compiler::ide_rebase_file`). Queries read an edited analysis through `Analysis::at` and
/// `Analysis::doc_span` and need none of this; the lints do, since they read the file's tree
/// and text whole, so it is done before them. `false` when the compile cannot be moved, and
/// the caller drops it.
pub(super) fn settle(analysis: &mut Analysis) -> bool {
    let Some(edits) = analysis.edits.take() else {
        return true;
    };
    let to_doc = |file, offset| edits.to_doc(file, offset);

    if analysis
        .compiler
        .ide_rebase_file(edits.file, edits.text.clone(), &to_doc)
        .is_err()
    {
        return false;
    }

    // The errors kept beside the compile: a span of the file or of a body's segment moves.
    for error in &mut analysis.errors {
        error.spans_mut(&mut |span| {
            if let (Some(start), Some(end)) =
                (to_doc(span.file, span.start), to_doc(span.file, span.end))
            {
                *span = Span {
                    file: edits.file,
                    start,
                    end,
                };
            }
        });
    }

    analysis.enriched = None;
    analysis.lints.clear();
    // Only the summaries the replaced bodies and moved spans touch are solved again.
    analysis.summaries.moved(edits.file);
    analysis.found.borrow_mut().clear();
    true
}

/// The path of the file `id` of `compiler`, when it is one on disk.
fn block_path(compiler: &jaic::sema::Compiler, id: FileId) -> Option<PathBuf> {
    compiler
        .src
        .sources
        .get(id)
        .path
        .as_file()
        .map(Path::to_path_buf)
}

#[cfg(test)]
mod stdlib_watch_tests {
    use std::sync::Arc;

    use super::Cache;

    #[test]
    fn emptying_the_cache_keeps_the_watch_the_workers_hold_and_gives_it_a_new_epoch() {
        let mut cache = Cache::default();
        let watch = Arc::clone(&cache.stdlib);
        let before = watch.current();
        let emptied = cache.emptied();

        assert!(Arc::ptr_eq(&watch, &emptied.stdlib));
        assert_ne!(watch.current(), before);
    }
}
