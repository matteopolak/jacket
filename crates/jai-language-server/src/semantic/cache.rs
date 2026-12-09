//! The cache of finished analyses.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};

use jaic::ide::lint_compile::CheckLimits;
use jaic::interrupt::Stop;
use jaic::source::FileId;
use jaic::target::TargetOs;

use super::compile::{Compiled, Mode};
use super::doc_map::Place;
use super::jobs::{Done, Job, Jobs, Output, Priority, Work};
use super::parses::parse_error;
use super::{
    ALTERNATES, Analysis, Buffers, BuildFacts, CACHED, Environment, SMALL_COST, SMALL_KEPT,
    SyntaxOf,
};

/// Bodies of one file replaced in a compile before the next edit checks the program again.
const MAX_REPLACED: usize = 64;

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
    /// Programs compiled so far.
    compiles: usize,
    /// What the compiles so far cost, interrupted ones included (`stats`).
    work: CompileWork,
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
    /// Which closed files every compile makes the syntax diagnostics of (`set_syntax`).
    syntax: Option<SyntaxOf>,
    /// Compiles handed to the workers (or found already there) so far: a caller that sees it
    /// move knows what it asked for is on its way (`handed_over`).
    handed: u64,
    /// Compiles made on a worker for `compile_detached`, by inputs key and whether library
    /// bodies were checked, newest last, until the caller that asked takes them.
    aside: Vec<(u64, bool, Analysis)>,
    /// Programs whose analysis came back from lints nobody waits for, until `take_linted`.
    linted: Vec<PathBuf>,
}

/// Compiles kept aside for `compile_detached` callers at once.
const ASIDE: usize = 2;

/// Where a compile's analysis goes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Keep {
    /// Among the kept ones, for every request.
    Cache,
    /// Aside, for the one caller that asked (`compile_detached`).
    Aside,
}

/// The compile workers and the compiles handed to them.
struct Workers {
    jobs: Jobs,
    pending: Vec<Pending>,
    next: u64,
    /// Frees the compiles the cache lets go of, on a thread of its own: dropping a large one
    /// takes over a hundred milliseconds, which the editor's thread would otherwise spend.
    freer: Sender<Vec<Analysis>>,
}

impl Workers {
    /// Every compile in hand stops: its result would answer for what was dropped.
    fn stop_all(&mut self) {
        for pending in &mut self.pending {
            pending.drop_result();
        }
    }
}

/// Work a worker has, with what its result needs when it comes back.
struct Pending {
    id: u64,
    stop: Arc<Stop>,
    /// What it makes is not wanted any more (`drop_result`). A lent analysis whose lints gave
    /// way to other work is still wanted.
    dropped: bool,
    out: Out,
    /// Files whose contents changed on disk since it was handed over: a compile that read one
    /// is dropped when it comes back, as a kept one is (`invalidate`).
    changed: Vec<PathBuf>,
    /// Files appeared or went away since then: the result is dropped.
    topology: bool,
}

/// What a worker has.
enum Out {
    Compile(Started),
    /// A kept analysis, lent for its lints (`Cache::warm_lints`).
    Lent {
        key: u64,
        root: PathBuf,
        dirs: Vec<PathBuf>,
        os: Option<TargetOs>,
        /// For lints nobody waits for (`Priority::Spare`): a request for the analysis takes
        /// it back (`Cache::recall_spare`).
        spare: bool,
        /// A request took it back, and waits for it.
        recalled: bool,
    },
}

impl Pending {
    /// Stops it, and drops what it makes when it comes back.
    fn drop_result(&mut self) {
        self.dropped = true;
        self.stop.request(true);
    }

    /// Whether it makes or holds the analysis of the inputs keyed `key`.
    fn answers(&self, key: u64, defers: bool) -> bool {
        !self.dropped
            && match &self.out {
                Out::Compile(started) => started.inputs.key == key && started.defers == defers,
                Out::Lent {
                    key: lent, ..
                } => *lent == key,
            }
    }

    /// A lend for lints nobody waits for (`Priority::Spare`) that no request took back.
    fn waited_for_by_none(&self) -> bool {
        !self.dropped
            && matches!(
                self.out,
                Out::Lent {
                    spare: true,
                    recalled: false,
                    ..
                }
            )
    }

    /// Whether what it read (`reads`) is still what the files hold.
    fn fresh(&self, reads: &jaic::shared::Shared<super::overlay::Reads>) -> bool {
        !self.topology && !self.changed.iter().any(|p| reads.borrow().reads_content(p))
    }

    fn of_program(&self, root: &Path, dirs: &[PathBuf], os: Option<TargetOs>) -> bool {
        match &self.out {
            Out::Compile(s) => s.root == root && s.dirs == dirs && s.os == os,
            Out::Lent {
                root: r,
                dirs: d,
                os: o,
                ..
            } => r == root && d == dirs && *o == os,
        }
    }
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
    /// It takes the place of the program's older compiles (see `Cache::compile_new`).
    replaces: bool,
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
            compiles: 0,
            work: CompileWork::default(),
            parses: shared_parses(),
            untrusted: false,
            defer_library_bodies: true,
            limits: CheckLimits::default(),
            recorded: BTreeMap::new(),
            recorded_version: 0,
            limit_hits: Vec::new(),
            workers: None,
            priority: Priority::Urgent,
            syntax: None,
            handed: 0,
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

/// What `Cache::lookup` is asked for.
#[derive(Clone, Copy)]
struct Ask {
    /// The analysis found takes the inputs as its own.
    remember: bool,
    /// An analysis with replaced bodies may answer.
    edited: bool,
}

/// A compile's open texts by canonical path, with the keys they are known by.
struct Inputs {
    quick: u64,
    key: u64,
    files: BTreeMap<PathBuf, Arc<[u8]>>,
}

/// Whether `analysis` answers for `files` as well as for the texts it was compiled from: every
/// changed buffer is unrelated, and opened or closed inputs still have their checked bytes. A
/// buffer is related when the compile read it, or when it stands for a file that is not on disk
/// and the compile listed a folder it lies in: a buffer over a file on disk changes no listing.
fn unaffected(
    analysis: &Analysis,
    files: &BTreeMap<PathBuf, Arc<[u8]>>,
    base: &dyn jaic::sema::FileSystem,
) -> bool {
    let reads = analysis.reads.borrow();
    let same = |old: &Arc<[u8]>, new: &Arc<[u8]>| Arc::ptr_eq(old, new) || old == new;
    let related =
        |path: &Path| reads.reads_content(path) || reads.concerns(path) && !base.is_file(path);

    analysis.files.iter().all(|(path, old)| {
        !related(path)
            || match files.get(path) {
                Some(new) => same(old, new),
                None => base
                    .read(path)
                    .is_some_and(|bytes| bytes.as_slice() == old.as_ref()),
            }
    }) && files.iter().all(|(path, text)| {
        analysis.files.contains_key(path)
            || !related(path)
            || std::iter::once(&analysis.compiler)
                .chain(analysis.others.iter().map(|p| &p.compiler))
                .any(|compiler| {
                    super::compile::find_file(compiler, path).is_some_and(|file| {
                        compiler.ide_records_source(file)
                            && compiler.src.sources.get(file).text.as_bytes() == text.as_ref()
                    })
                })
    })
}

pub(super) fn hash(
    root: &Path,
    dirs: &[PathBuf],
    files: &BTreeMap<PathBuf, Arc<[u8]>>,
    os: Option<TargetOs>,
) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = jaic::fxhash::FxHasher::default();

    format!("{os:?}").hash(&mut h);
    root.hash(&mut h);
    dirs.hash(&mut h);
    files.hash(&mut h);
    h.finish()
}

/// A key for inputs by the map of texts they share rather than its contents: equal only for
/// the very same map (or one at the same address, which `Analysis::quick` keeps alive).
fn quick_key(root: &Path, dirs: &[PathBuf], files: &Buffers, os: Option<TargetOs>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = jaic::fxhash::FxHasher::default();

    os.map(|os| os as u8).hash(&mut h);
    h.write(root.as_os_str().as_encoded_bytes());

    for dir in dirs {
        h.write(dir.as_os_str().as_encoded_bytes());
    }

    (Arc::as_ptr(files) as usize).hash(&mut h);
    h.finish()
}

impl Cache {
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

        Self {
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

    /// Compile on worker threads from now on: a compile asked for is handed over and the ask
    /// answers `None`, and `collect` keeps it once it is done. `wake` is called on a worker
    /// after each compile it finishes.
    pub(crate) fn use_workers(&mut self, wake: Arc<dyn Fn() + Send + Sync>) {
        let (freer, freed) = channel::<Vec<Analysis>>();

        // A compile's syntax trees are dropped recursively: the stack a compile worker has.
        std::thread::Builder::new()
            .name("jailsp-free".into())
            .stack_size(1 << 30)
            .spawn(move || {
                jaic::priority::lower();

                for compiles in freed {
                    drop(compiles);
                }
            })
            .expect("the thread that frees compiles starts");
        self.workers = Some(Workers {
            jobs: Jobs::new(wake),
            pending: Vec::new(),
            next: 0,
            freer,
        });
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

    /// Moves each time a compile is asked of the workers, so a caller can tell that what it
    /// asked for was handed over rather than not wanted.
    pub(crate) fn handed_over(&self) -> u64 {
        self.handed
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

    /// Whether workers have compiles in hand that `collect` has not taken back yet, and that
    /// something waits for: an analysis lent for lints nobody waits for is not one, until a
    /// request takes it back (`recall_spare`).
    pub(crate) fn compiles_waiting(&self) -> bool {
        self.workers
            .as_ref()
            .is_some_and(|w| w.pending.iter().any(|p| !p.waited_for_by_none()))
    }

    /// Keeps the compiles the workers finished since the last call, each in place of the
    /// program's older ones (as a compile on this thread would be); whether any was kept.
    pub(crate) fn collect(&mut self) -> bool {
        let Some(workers) = &mut self.workers else {
            return false;
        };
        let done: Vec<Done> = workers.jobs.finished().collect();
        let mut kept = false;

        for Done {
            id,
            output,
            seconds,
        } in done
        {
            let Some(workers) = &mut self.workers else {
                break;
            };
            let Some(at) = workers.pending.iter().position(|p| p.id == id) else {
                continue;
            };
            let pending = workers.pending.remove(at);

            match (&pending.out, output) {
                (Out::Compile(_), Output::Compiled(compiled)) => {
                    let compiled = compiled
                        .filter(|c| !pending.dropped && pending.fresh(&c.reads))
                        .map(|c| *c);
                    let Out::Compile(started) = pending.out else {
                        unreachable!()
                    };

                    kept |= self.keep(started, compiled, seconds);
                }
                (
                    Out::Lent {
                        spare,
                        root,
                        ..
                    },
                    Output::Linted(analysis),
                ) => {
                    self.work.lint_seconds += seconds;

                    if self.take_back(&pending, *analysis) {
                        kept = true;

                        if *spare {
                            self.linted.push(root.clone());
                        }
                    }
                }
                _ => unreachable!("a worker answers the work it was given"),
            }
        }

        kept
    }

    /// Keeps a compile a worker finished, in place of the program's older ones (as a compile on
    /// this thread would be); whether it was kept.
    fn keep(&mut self, started: Started, compiled: Option<Compiled>, seconds: f64) -> bool {
        let Started {
            replaces,
            keep,
            defers,
            pin,
            ..
        } = started;
        let key = started.inputs.key;
        let Some(mut analysis) = self.finish(started, compiled, seconds) else {
            return false;
        };

        if keep == Keep::Aside {
            if self.aside.len() >= ASIDE {
                self.retired.push(self.aside.remove(0).2);
            }

            self.aside.push((key, defers, analysis));

            return true;
        }

        analysis.pinned = pin;

        // Idle time did not come between the edits: what was retired then goes now,
        // rather than piling up beside the compile this one makes.
        self.free_retired();

        if replaces {
            self.retire(|_, a| {
                a.root == analysis.root && a.dirs == analysis.dirs && a.os == analysis.os
            });
        }

        self.make_room(analysis.os, &analysis.root.clone());
        self.entries.push(analysis);
        true
    }

    /// Makes the lints of `groups` in the kept analysis keyed `key`: whether they are all there
    /// now. With workers the analysis is lent to one while they are made (false now, and
    /// `collect` keeps it again); a request for it meanwhile waits for it, as for a compile.
    pub(crate) fn warm_lints(
        &mut self,
        key: u64,
        groups: &[(jailint::config::Config, Vec<PathBuf>)],
    ) -> bool {
        let Some(at) = self.entries.iter().rposition(|a| a.key == key) else {
            return false;
        };

        if !self.entries[at].lints_missing(groups) {
            return true;
        }

        let Some(workers) = &mut self.workers else {
            return self.entries[at].warm_lints(groups);
        };
        let analysis = self.entries.remove(at);
        let id = workers.next;

        self.handed += 1;
        let stop = Arc::new(Stop::default());
        let out = Out::Lent {
            key,
            root: analysis.root.clone(),
            dirs: analysis.dirs.clone(),
            os: analysis.os,
            spare: self.priority == Priority::Spare,
            recalled: false,
        };

        workers.next += 1;
        workers.jobs.submit(
            id,
            Work::Lint(Box::new(analysis), groups.to_vec()),
            Arc::clone(&stop),
            self.priority,
        );
        workers.pending.push(Pending {
            id,
            stop,
            dropped: false,
            out,
            changed: Vec::new(),
            topology: false,
        });
        false
    }

    /// Keeps an analysis lent for its lints again, linted as far as it got; whether it was
    /// kept. Read from files that changed since, or a newer compile of the program was asked
    /// for meanwhile: dropped, as a kept one would be.
    fn take_back(&mut self, pending: &Pending, analysis: Analysis) -> bool {
        if pending.dropped || !pending.fresh(&analysis.reads) {
            self.retired.push(analysis);
            return false;
        }

        self.make_room(analysis.os, &analysis.root.clone());
        self.entries.push(analysis);
        true
    }

    /// Whether an analysis is lent for lints nobody waits for.
    pub(crate) fn spare_lent(&self) -> bool {
        self.spare_lends().next().is_some()
    }

    /// Whether the analysis of `root` is lent for lints nobody waits for.
    pub(crate) fn spare_lent_for(&self, root: &Path, dirs: &[PathBuf]) -> bool {
        self.spare_lends().any(|p| p.of_program(root, dirs, None))
    }

    fn spare_lends(&self) -> impl Iterator<Item = &Pending> {
        self.workers
            .iter()
            .flat_map(|w| &w.pending)
            .filter(|p| p.waited_for_by_none())
    }

    /// The programs whose analysis came back from lints nobody waits for since the last call.
    pub(crate) fn take_linted(&mut self) -> Vec<PathBuf> {
        std::mem::take(&mut self.linted)
    }

    /// A request needs the program `root` while its analysis is lent for lints nobody waits
    /// for: taken back now if they had not started, else they are asked to give way and it
    /// comes back with the next `collect`.
    fn recall_spare(&mut self, root: &Path, dirs: &[PathBuf], os: Option<TargetOs>) {
        if self.priority == Priority::Spare {
            return;
        }

        let Some(workers) = &mut self.workers else {
            return;
        };
        let Some(at) = workers.pending.iter().position(|p| {
            !p.dropped
                && matches!(
                    p.out,
                    Out::Lent {
                        spare: true,
                        ..
                    }
                )
                && p.of_program(root, dirs, os)
        }) else {
            return;
        };

        if let Some(Work::Lint(analysis, _)) = workers.jobs.recall(workers.pending[at].id) {
            let pending = workers.pending.remove(at);

            self.take_back(&pending, *analysis);
        } else if let Out::Lent {
            recalled, ..
        } = &mut workers.pending[at].out
        {
            *recalled = true;
        }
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
            ..self.work
        }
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
            let _ = workers.freer.send(retired);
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
        self.retire(|_, a| topology || a.reads.borrow().reads_content(path));

        for pending in self.workers.iter_mut().flat_map(|w| &mut w.pending) {
            pending.topology |= topology;
            pending.changed.push(path.to_path_buf());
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

    /// Drop the lints found so far (their settings changed); the compiles stay, but those lent
    /// for their lints go.
    pub(crate) fn forget_lints(&mut self) {
        for pending in self.workers.iter_mut().flat_map(|w| &mut w.pending) {
            if matches!(pending.out, Out::Lent { .. }) {
                pending.drop_result();
            }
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

        if !settle(&mut self.entries[at]) {
            self.entries.remove(at);
            return None;
        }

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
        self.analyze_with(env, root, dirs, files, os, false)
    }

    /// Like `analyze`, for a caller that places what it finds through `Analysis::edits` (the
    /// check findings): the analysis may hold replaced bodies whose spans have not moved yet
    /// (see `Cache::replace_body` and `settle`).
    pub(crate) fn analyze_edited(
        &mut self,
        env: &Environment,
        root: &Path,
        dirs: &[PathBuf],
        files: Buffers,
    ) -> Option<&mut Analysis> {
        self.analyze_with(env, root, dirs, files, None, true)
    }

    fn analyze_with(
        &mut self,
        env: &Environment,
        root: &Path,
        dirs: &[PathBuf],
        files: Buffers,
        os: Option<TargetOs>,
        edited: bool,
    ) -> Option<&mut Analysis> {
        self.recall_spare(root, dirs, os);

        let at = match self.lookup(
            env,
            root,
            dirs,
            &files,
            os,
            Ask {
                remember: true,
                edited,
            },
        ) {
            Ok(at) => at,
            // One body edited: replaced in the kept compile, whose spans then move to the text
            // now unless the caller places them itself.
            Err(inputs) => match os
                .is_none()
                .then(|| self.replace_body(root, dirs, &files, &inputs))
                .flatten()
            {
                Some(at) if edited || settle(&mut self.entries[at]) => at,
                replaced => {
                    // Replaced but not moved: the compile answers for no text.
                    if let Some(at) = replaced {
                        self.entries.remove(at);
                    }

                    let analysis = self.compile_new(env, root, dirs, files, inputs, os)?;

                    self.entries.push(analysis);
                    self.entries.len() - 1
                }
            },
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
        // A compile of the same program from text that parses will check, and everything the
        // older one can answer (completion after an unchanged prefix) it answers too, so the
        // older one goes once the new one is made.
        let replaces = inputs
            .files
            .values()
            .all(|bytes| std::str::from_utf8(bytes).is_ok_and(|text| parse_error(text).is_none()));
        let (job, started) = self.start(env, root, dirs, files, inputs, os, replaces, Keep::Cache);

        if self.workers.is_some() {
            self.hand_over(job, started);
            return None;
        }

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
        let at = self
            .lookup(
                env,
                root,
                dirs,
                files,
                None,
                Ask {
                    remember: false,
                    edited: false,
                },
            )
            .ok()?;
        Some(&mut self.entries[at])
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

        if !settle(&mut self.entries[at]) {
            self.entries.remove(at);
            return None;
        }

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

            let (job, started) =
                self.start(env, root, dirs, files, inputs, None, false, Keep::Aside);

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

        let (job, started) = self.start(env, root, dirs, files, inputs, None, false, Keep::Aside);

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
            key: hash(root, dirs, &files, os),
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
        ask: Ask,
    ) -> Result<usize, Inputs> {
        let Ask {
            remember,
            edited,
        } = ask;
        // The same buffers as last time (the session hands out its inputs again until a
        // document changes): no need to hash megabytes of text to know it is the same program.
        let quick = quick_key(root, dirs, given, os);

        if let Some(at) = self
            .entries
            .iter()
            .position(|a| a.quick.as_ref().is_some_and(|(k, _)| *k == quick))
        {
            if edited || settle(&mut self.entries[at]) {
                return Ok(at);
            }

            self.entries.remove(at);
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

        if !edited && !settle(&mut self.entries[at]) {
            self.entries.remove(at);
            return Err(inputs);
        }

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

    /// Make the newest kept compile of `root` answer for `inputs` by replacing the one
    /// procedure body they edited, and where it is now. Only when a single open file differs
    /// from what the compile read, and the difference lies inside one body that
    /// `Compiler::ide_replace_body` takes; otherwise `None` and nothing is changed.
    fn replace_body(
        &mut self,
        root: &Path,
        dirs: &[PathBuf],
        given: &Buffers,
        inputs: &Inputs,
    ) -> Option<usize> {
        let at = self.entries.iter().rposition(|a| {
            a.os.is_none()
                && a.root == root
                && a.dirs == dirs
                && a.usable
                && a.others.is_empty()
                // Stopped before it was done: facts are missing that an edit might need.
                && (!a.errors.is_empty() || a.complete)
        });
        let at = at?;
        let entry = &mut self.entries[at];

        if !entry.files.keys().eq(inputs.files.keys()) {
            return None;
        }

        let mut differing = inputs.files.iter().filter(|(path, new)| {
            let old = &entry.files[*path];

            !(Arc::ptr_eq(old, new) || old == *new)
        });
        let (path, new) = differing.next()?;

        if differing.next().is_some() {
            return None;
        }

        let old = entry.files[path].clone();
        let file = entry.file(path)?;
        let new_text: Arc<str> = Arc::from(std::str::from_utf8(new).ok()?);
        let (prefix, suffix) = super::shift::common_ends(&old, new);
        let (start, old_end) = (prefix, old.len() - suffix);
        let growth = new.len() as isize - old.len() as isize;
        let mut edits = entry.edits.clone().unwrap_or_else(|| super::edited::Edits {
            file,
            map: super::doc_map::DocMap::default(),
            text: Arc::from(""),
        });

        // Many bodies replaced already: a check of the program starts the map over.
        if edits.map.len() >= MAX_REPLACED {
            return None;
        }

        let (target, from, to) = match (edits.map.to_compile(start), edits.map.to_compile(old_end))
        {
            (Place::Checked(from), Place::Checked(to)) => (file, from, to),
            (Place::Replaced(a, from), Place::Replaced(b, to)) if a == b => (a, from, to),
            _ => return None,
        };
        let (id, block) = entry
            .compiler
            .ide_body_containing(target, from as u32, to as u32)?;
        let (block_start, block_end) = edits.place(block)?;
        let block_now = (block_start, block_end.wrapping_add_signed(growth));
        let segment = FileId(entry.compiler.src.sources.len() as u32);
        let errors = match entry
            .compiler
            .ide_replace_body(id, &new_text, block_now.0..block_now.1)
        {
            Ok(errors) => errors,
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
        entry.errors.retain(|e| {
            !(e.span.file == block.file && block.start <= e.span.start && e.span.end <= block.end)
        });

        // A body that fails because of a declaration elsewhere (a constant it uses that does not
        // resolve) returns that declaration's error too, which the entry already holds: a check
        // of the program reports it once.
        for error in errors {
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
        replaces: bool,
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
            replaces,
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

    /// Hands the compile to the workers, unless they already have one of the same texts. A
    /// compile they have of the same program from other texts stops: it answers for texts
    /// that are gone.
    fn hand_over(&mut self, job: Job, started: Started) {
        let workers = self
            .workers
            .as_mut()
            .expect("compiles are handed over to workers");

        self.handed += 1;

        if workers
            .pending
            .iter()
            .any(|p| p.answers(started.inputs.key, started.defers))
        {
            self.compiles -= 1;
            return;
        }

        for pending in workers
            .pending
            .iter_mut()
            .filter(|p| p.of_program(&started.root, &started.dirs, started.os))
        {
            pending.drop_result();
        }

        let id = workers.next;
        let stop = Arc::new(Stop::default());

        workers.next += 1;
        workers.jobs.submit(
            id,
            Work::Compile(Box::new(job)),
            Arc::clone(&stop),
            self.priority,
        );
        workers.pending.push(Pending {
            id,
            stop,
            dropped: false,
            out: Out::Compile(started),
            changed: Vec::new(),
            topology: false,
        });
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
/// (`Compiler::ide_rebase_file`), so every query answers from it as from any other. Done on
/// the first query that does not place what it finds through `Analysis::edits`; `false` when
/// the compile cannot be moved, and the caller drops it.
fn settle(analysis: &mut Analysis) -> bool {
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
                *span = jaic::source::Span {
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
