//! The compiles handed to worker threads, and the analyses lent to them for their lints, until
//! `Cache::collect` takes them back.
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};

use jaic::interrupt::Stop;
use jaic::shared::Shared;
use jaic::target::TargetOs;

use super::{Cache, Keep, Started};
use crate::semantic::compile::Compiled;
use crate::semantic::jobs::{Done, Job, Jobs, Output, Priority, Work};
use crate::semantic::overlay::Reads;
use crate::semantic::{Analysis, Buffers, CACHED, Environment, SMALL_COST};

/// Compiles kept aside for `compile_detached` callers at once.
const ASIDE: usize = 2;

/// The compile workers and the compiles handed to them.
pub(super) struct Workers {
    jobs: Jobs,
    pending: Vec<Pending>,
    next: u64,
    /// Frees the compiles the cache lets go of, on a thread of its own: dropping a large one
    /// takes over a hundred milliseconds, which the editor's thread would otherwise spend.
    freer: Sender<Box<dyn Send>>,
}

impl Workers {
    /// Every compile in hand stops: its result would answer for what was dropped.
    pub(super) fn stop_all(&mut self) {
        for pending in &mut self.pending {
            pending.drop_result();
        }
    }

    /// Every compile in hand of the program `root` stops.
    pub(super) fn stop_program(&mut self, root: &Path) {
        for pending in &mut self.pending {
            if pending.out.root() == root {
                pending.drop_result();
            }
        }
    }

    /// `path` changed on disk (`topology`: files appeared or went away): a compile in hand that
    /// read it is dropped when it comes back, as a kept one is.
    pub(super) fn changed(&mut self, path: &Path, topology: bool) {
        for pending in &mut self.pending {
            if topology {
                pending.moved.push(path.to_path_buf());
            }

            pending.changed.push(path.to_path_buf());
        }
    }

    /// The analyses lent for their lints are not taken back.
    pub(super) fn drop_lends(&mut self) {
        for pending in &mut self.pending {
            if matches!(pending.out, Out::Lent { .. }) {
                pending.drop_result();
            }
        }
    }

    /// Frees `compiles` (or a compile nothing wants) on the thread that frees them.
    pub(super) fn free(&self, compiles: impl Send + 'static) {
        let _ = self.freer.send(Box::new(compiles));
    }
}

/// Work a worker has, with what its result needs when it comes back.
struct Pending {
    id: u64,
    stop: Arc<Stop>,
    /// What it makes is not wanted any more (`drop_result`). A lent analysis whose lints gave
    /// way to other work is still wanted.
    dropped: bool,
    /// A request waits for the compile (see `Cache::set_answering`): work nobody waits for does
    /// not drop it.
    awaited: bool,
    out: Out,
    /// Files whose contents changed on disk since it was handed over: a compile that read one
    /// is dropped when it comes back, as a kept one is (`invalidate`).
    changed: Vec<PathBuf>,
    /// Files appeared or went away since then: the result is dropped.
    moved: Vec<PathBuf>,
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

impl Out {
    fn root(&self) -> &Path {
        match self {
            Out::Compile(started) => &started.root,
            Out::Lent {
                root, ..
            } => root,
        }
    }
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
    fn fresh(&self, reads: &Shared<Reads>) -> bool {
        let reads = reads.borrow();

        !self.moved.iter().any(|p| reads.concerns(p))
            && !self.changed.iter().any(|p| reads.reads_content(p))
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

impl Cache {
    /// Compile on worker threads from now on: a compile asked for is handed over and the ask
    /// answers `None`, and `collect` keeps it once it is done. `wake` is called on a worker
    /// after each compile it finishes.
    pub(crate) fn use_workers(&mut self, wake: Arc<dyn Fn() + Send + Sync>) {
        let (freer, freed) = channel::<Box<dyn Send>>();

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

    /// Whether workers have compiles in hand that `collect` has not taken back yet, and that
    /// something waits for: an analysis lent for lints nobody waits for is not one, until a
    /// request takes it back (`recall_spare`).
    pub(crate) fn compiles_waiting(&self) -> bool {
        self.workers
            .as_ref()
            .is_some_and(|w| w.pending.iter().any(|p| !p.waited_for_by_none()))
    }

    /// Whether a compile in hand is one whose result is wanted: a compile that newer text
    /// stopped is not, whatever it still does on its worker.
    pub(crate) fn compiles_awaited(&self) -> bool {
        self.workers
            .as_ref()
            .is_some_and(|w| w.pending.iter().any(|p| !p.dropped))
    }

    /// Whether a worker is compiling the program `root`, for a result that is wanted.
    pub(crate) fn is_compiling(&self, root: &Path) -> bool {
        self.workers.as_ref().is_some_and(|w| {
            w.pending
                .iter()
                .any(|p| !p.dropped && matches!(&p.out, Out::Compile(s) if s.root == root))
        })
    }

    /// Counts the ask being answered as one that waits for a compile in hand (see
    /// `handed_over`).
    pub(crate) fn wait_for_compile(&mut self) {
        self.handed += 1;
    }

    /// See `Jobs::debug_panic_next`.
    pub(crate) fn debug_panic_next_job(&self) {
        if let Some(workers) = &self.workers {
            workers.jobs.debug_panic_next();
        }
    }

    /// Keeps the compiles the workers finished since the last call, each in place of the
    /// program's older ones (as a compile on this thread would be); whether any was kept.
    ///
    /// A job that panicked panics here, once the others are taken in: its caller handles it
    /// as a panic of its own.
    pub(crate) fn collect(&mut self) -> bool {
        let Some(workers) = &mut self.workers else {
            return false;
        };
        let done: Vec<Done> = workers.jobs.finished().collect();
        let mut kept = false;
        let mut panicked = None;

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
                    let compiled = match compiled {
                        Some(c) if !pending.dropped && pending.fresh(&c.reads) => Some(*c),
                        unwanted => {
                            workers.free(unwanted);
                            None
                        }
                    };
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
                    Output::Linted(analysis, settled),
                ) => {
                    self.work.lint_seconds += seconds;

                    if !settled {
                        // It answers for no text: what waits for it compiles anew.
                        self.retired.push(*analysis);
                        kept = true;
                    } else if self.take_back(&pending, *analysis) {
                        kept = true;

                        if *spare {
                            self.linted.push(root.clone());
                        }
                    }
                }
                (_, Output::Panicked(panic)) => panicked = Some(panic),
                _ => unreachable!("a worker answers the work it was given"),
            }
        }

        if let Some(panic) = panicked {
            std::panic::resume_unwind(panic);
        }

        kept
    }

    /// Keeps a compile a worker finished, in place of the program's older ones (as a compile on
    /// this thread would be); whether it was kept.
    fn keep(&mut self, started: Started, compiled: Option<Compiled>, seconds: f64) -> bool {
        let Started {
            keep,
            defers,
            pin,
            ..
        } = started;
        let key = started.inputs.key;
        let replaces = compiled.as_ref().is_some_and(|c| c.parses);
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

    /// Settles (see `cache::settle`) the kept analysis keyed `key` where it is, dropping it when
    /// it cannot be: whether it is kept, settled.
    pub(crate) fn settle(&mut self, key: u64) -> bool {
        let Some(at) = self.entries.iter().rposition(|a| a.key == key) else {
            return false;
        };

        if super::settle(&mut self.entries[at]) {
            return true;
        }

        self.entries.remove(at);
        false
    }

    /// Makes the lints of `groups` in the kept analysis keyed `key`: whether they are all there
    /// now. With workers the analysis is lent to one while they are made (false now, and
    /// `collect` keeps it again); a request for it meanwhile takes it back (`hand_over`), and
    /// the lints go on later.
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
            return self.settle(key) && self.entries[at].warm_lints(groups);
        };
        let analysis = self.entries.remove(at);
        let id = workers.next;
        // Lints a request already stopped once no longer give way to jobs that come: asked for
        // every few moments, they would be stopped each time and never end.
        let priority = if self.priority == Priority::Spare && self.lints_stopped.contains(&key) {
            Priority::Idle
        } else {
            self.priority
        };

        self.handed += 1;
        let stop = Arc::new(Stop::default());
        let out = Out::Lent {
            key,
            root: analysis.root.clone(),
            dirs: analysis.dirs.clone(),
            os: analysis.os,
            spare: priority == Priority::Spare,
            recalled: false,
        };

        workers.next += 1;
        workers.jobs.submit(
            id,
            Work::Lint(Box::new(analysis), groups.to_vec()),
            Arc::clone(&stop),
            priority,
        );
        workers.pending.push(Pending {
            id,
            stop,
            dropped: false,
            awaited: false,
            out,
            changed: Vec::new(),
            moved: Vec::new(),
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

        // The lints of a program indexed beside the next one's compile: what that compile
        // made room for stays, and the oldest finished one goes.
        if matches!(
            pending.out,
            Out::Lent {
                spare: true,
                ..
            }
        ) {
            let root = analysis.root.clone();

            self.entries.push(analysis);
            self.make_room_for_lints_back(&root);
        } else {
            self.make_room(analysis.os, &analysis.root.clone());
            self.entries.push(analysis);
        }

        true
    }

    /// Retires the oldest compiles nothing waits for, besides the one of `back`, until no more
    /// than `CACHED` large ones are kept.
    fn make_room_for_lints_back(&mut self, back: &Path) {
        while self.entries.iter().filter(|a| a.cost > SMALL_COST).count() > CACHED {
            let Some(victim) = self.finished_entry(back) else {
                return;
            };

            self.retire(|at, _| at == victim);
        }
    }

    /// The oldest kept large compile that may go: not pinned, not the one of `except`, and not
    /// one whose lints have not been taken yet.
    fn finished_entry(&self, except: &Path) -> Option<usize> {
        self.entries.iter().position(|a| {
            a.cost > SMALL_COST
                && a.idle
                && !a.pinned
                && a.root != except
                && !self.linted.contains(&a.root)
        })
    }

    /// Whether an analysis is lent for lints nobody waits for.
    pub(crate) fn spare_lent(&self) -> bool {
        self.spare_lends().next().is_some()
    }

    /// Whether another compile may be made beside an analysis lent for lints: the compiles
    /// kept and those lent leave room for it within `CACHED` (the one being made is more).
    pub(crate) fn room_beside_lent(&mut self) -> bool {
        let lent = self.spare_lends().count();

        while self.entries.iter().filter(|a| a.cost > SMALL_COST).count() + lent > CACHED {
            let Some(victim) = self.finished_entry(Path::new("")) else {
                return false;
            };

            self.retire(|at, _| at == victim);
        }

        true
    }

    /// Whether a kept analysis answers for `root` with `files` open, asking for no compile.
    pub(crate) fn has_kept(
        &mut self,
        env: &Environment,
        root: &Path,
        dirs: &[PathBuf],
        files: Buffers,
    ) -> bool {
        self.lookup(env, root, dirs, &files, None, false).is_ok()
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

    /// A request answers from the cache alone, and the compile of exactly `files` may be lent
    /// for lints: it is asked back, as `analyze` asks, and is here now when they had not
    /// started. A request would otherwise answer from an older compile for as long as the
    /// lends go on.
    pub(crate) fn recall_exact(
        &mut self,
        env: &Environment,
        root: &Path,
        dirs: &[PathBuf],
        files: &Buffers,
    ) {
        let lent = |p: &Pending| {
            !p.dropped && matches!(p.out, Out::Lent { .. }) && p.of_program(root, dirs, None)
        };

        // Keying the texts costs a hash of them: only when something is out.
        if !self.workers.iter().flat_map(|w| &w.pending).any(lent) {
            return;
        }

        let key = self.inputs(env, root, dirs, files, None).key;

        if self
            .workers
            .iter()
            .flat_map(|w| &w.pending)
            .any(|p| lent(p) && p.answers(key, false))
            && self.recall_lend(root, dirs, None, !self.answering)
        {
            self.handed += 1;
        }
    }

    /// A document changed: what lints were stopped for before no longer counts against
    /// stopping them again, for the compile of the edit.
    pub(crate) fn edited(&mut self) {
        self.lints_stopped.clear();
    }

    /// A request has no analysis of `root` here to answer from: when it is lent for lints, they
    /// give way (and go on later), and the request waits for it to come back, as for a compile
    /// (counted in `handed_over`). Whether it waits.
    pub(crate) fn wait_for_lent(&mut self, root: &Path, dirs: &[PathBuf]) -> bool {
        self.recall_lend(root, dirs, None, !self.answering);

        let lent = self.workers.iter().flat_map(|w| &w.pending).any(|p| {
            !p.dropped && matches!(p.out, Out::Lent { .. }) && p.of_program(root, dirs, None)
        });

        self.handed += u64::from(lent);
        lent
    }

    /// A request needs the program `root` while its analysis is lent for lints nobody waits
    /// for: taken back now if they had not started, else they are asked to give way and it
    /// comes back with the next `collect`.
    pub(super) fn recall_spare(&mut self, root: &Path, dirs: &[PathBuf], os: Option<TargetOs>) {
        if self.priority != Priority::Spare {
            self.recall_lend(root, dirs, os, true);
        }
    }

    /// An edit of the program `root` while its analysis is lent for lints: it comes back (as
    /// in `recall_spare`), for the edited body to be replaced in it rather than the program
    /// compiled anew. Whether it is still out: the ask then counts as handed over, to wait for
    /// it. An analysis lent with the texts keyed `key` is not edited: `hand_over` takes it back
    /// for the ask.
    pub(super) fn recall_for_edit(&mut self, root: &Path, dirs: &[PathBuf], key: u64) -> bool {
        if self.workers.as_ref().is_some_and(|w| {
            w.pending
                .iter()
                .any(|p| matches!(p.out, Out::Lent { .. }) && p.answers(key, false))
        }) {
            return false;
        }

        let out = self.recall_lend(root, dirs, None, false);

        self.handed += u64::from(out);
        out
    }

    /// Takes back the analysis of `root` lent for lints (`spare_only`: one nobody waits for):
    /// now if they had not started, else they stop, keeping what they made, and it comes back
    /// with the next `collect`. Whether it is still out.
    fn recall_lend(
        &mut self,
        root: &Path,
        dirs: &[PathBuf],
        os: Option<TargetOs>,
        spare_only: bool,
    ) -> bool {
        let Some(workers) = &mut self.workers else {
            return false;
        };
        let Some(at) = workers.pending.iter().position(|p| {
            !p.dropped
                && matches!(p.out, Out::Lent { spare, .. } if spare || !spare_only)
                && p.of_program(root, dirs, os)
        }) else {
            return false;
        };

        if let Some(Work::Lint(analysis, _)) = workers.jobs.recall(workers.pending[at].id) {
            let pending = workers.pending.remove(at);

            self.take_back(&pending, *analysis);

            return false;
        }

        let pending = &mut workers.pending[at];
        let Out::Lent {
            key,
            recalled,
            ..
        } = &mut pending.out
        else {
            return false;
        };

        // The lints go on later from where they stopped, but what they share is made again, so
        // requests that come every few moments would stop them each time and they would never
        // end. For one that waits for them (`patient`), stopped once, they run on. Any other
        // does not wait, and stops them twice before they run on all the same.
        let stops = self.lints_stopped.iter().filter(|k| *k == key).count();

        if stops
            < if self.patient {
                1
            } else {
                2
            }
        {
            if self.lints_stopped.len() >= 32 {
                self.lints_stopped.remove(0);
            }

            self.lints_stopped.push(*key);
            pending.stop.request(true);
        }

        *recalled = true;
        true
    }

    /// Hands the compile to the workers, unless they already have one of the same texts (an
    /// analysis of them lent for its lints is taken back for a request). A compile they have
    /// of the same program from other texts stops: it answers for texts that are gone.
    pub(super) fn hand_over(&mut self, job: Job, started: Started) {
        let workers = self
            .workers
            .as_mut()
            .expect("compiles are handed over to workers");

        self.handed += 1;

        if let Some(found) = workers
            .pending
            .iter_mut()
            .find(|p| p.answers(started.inputs.key, started.defers))
        {
            found.awaited |= self.answering;
            let lent = matches!(found.out, Out::Lent { .. });

            self.compiles -= 1;

            // A request waits for the analysis, not for its lints: they give way, and are made
            // on from where they stopped.
            if lent && self.answering {
                self.recall_lend(&started.root, &started.dirs, started.os, false);
            } else if !lent {
                self.checking += 1;
            }

            return;
        }

        // A compile nobody waits for (a completion's placeholder text) does not take the place
        // of one a request waits for: each would drop the other's for ever. It is asked for
        // again, and runs once that one is in.
        if !self.answering
            && workers.pending.iter().any(|p| {
                p.awaited && !p.dropped && p.of_program(&started.root, &started.dirs, started.os)
            })
        {
            self.compiles -= 1;
            return;
        }

        self.checking += 1;
        self.work.beside_lints +=
            usize::from(workers.pending.iter().any(Pending::waited_for_by_none));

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
            awaited: self.answering,
            out: Out::Compile(started),
            changed: Vec::new(),
            moved: Vec::new(),
        });
    }
}
