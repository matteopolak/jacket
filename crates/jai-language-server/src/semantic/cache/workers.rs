//! The compiles handed to worker threads, and the analyses lent to them for their lints, until
//! `Cache::collect` takes them back.
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};

use jaic::interrupt::Stop;
use jaic::shared::Shared;
use jaic::target::TargetOs;

use super::{Cache, Keep, Started};
use crate::semantic::Analysis;
use crate::semantic::compile::Compiled;
use crate::semantic::jobs::{Done, Job, Jobs, Output, Priority, Work};
use crate::semantic::overlay::Reads;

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
            pending.topology |= topology;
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
    /// A kept analysis whose replaced bodies' spans are moved to the text now (`settle`).
    Settle {
        key: u64,
        root: PathBuf,
        dirs: Vec<PathBuf>,
    },
}

impl Out {
    fn root(&self) -> &Path {
        match self {
            Out::Compile(started) => &started.root,
            Out::Lent {
                root, ..
            }
            | Out::Settle {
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
                }
                | Out::Settle {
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
            Out::Settle {
                root: r,
                dirs: d,
                ..
            } => r == root && d == dirs && os.is_none(),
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
                (
                    Out::Settle {
                        ..
                    },
                    Output::Settled(analysis, settled),
                ) => {
                    if settled {
                        kept |= self.take_back(&pending, *analysis);
                    } else {
                        // It answers for no text: what waited for it compiles anew.
                        self.retired.push(*analysis);
                        kept = true;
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

    /// Moves the spans of the kept analysis at `at`, whose bodies were replaced, to the text
    /// now, on a worker; `collect` keeps it again. What asks for it meanwhile waits for it, as
    /// for a compile.
    pub(super) fn settle_on_worker(&mut self, at: usize) {
        let Some(workers) = &mut self.workers else {
            return;
        };
        let analysis = self.entries.remove(at);
        let id = workers.next;
        let out = Out::Settle {
            key: analysis.key,
            root: analysis.root.clone(),
            dirs: analysis.dirs.clone(),
        };

        let stop = Arc::new(Stop::default());

        self.handed += 1;
        workers.next += 1;
        workers.jobs.submit(
            id,
            Work::Settle(Box::new(analysis)),
            Arc::clone(&stop),
            Priority::Urgent,
        );
        workers.pending.push(Pending {
            id,
            stop,
            dropped: false,
            out,
            changed: Vec::new(),
            topology: false,
        });
    }

    /// Whether an analysis of the program is being settled (`settle_on_worker`): if so, the
    /// ask counts as handed over, to wait for it.
    pub(super) fn waiting_to_settle(&mut self, root: &Path, dirs: &[PathBuf]) -> bool {
        let settling = self.workers.iter().flat_map(|w| &w.pending).any(|p| {
            !p.dropped && matches!(p.out, Out::Settle { .. }) && p.of_program(root, dirs, None)
        });

        self.handed += u64::from(settling);
        settling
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
    pub(super) fn recall_spare(&mut self, root: &Path, dirs: &[PathBuf], os: Option<TargetOs>) {
        if self.priority != Priority::Spare {
            self.recall_lend(root, dirs, os, true);
        }
    }

    /// An edit of the program `root` while its analysis is lent for lints: it comes back (as
    /// in `recall_spare`), for the edited body to be replaced in it rather than the program
    /// compiled anew. Whether it is still out: the ask then counts as handed over, to wait for
    /// it. An analysis lent with the texts keyed `key` is not edited: the ask waits for its
    /// lints instead (`hand_over` finds it out).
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

        pending.stop.request(true);

        if let Out::Lent {
            recalled, ..
        } = &mut pending.out
        {
            *recalled = true;
        }

        true
    }

    /// Hands the compile to the workers, unless they already have one of the same texts. A
    /// compile they have of the same program from other texts stops: it answers for texts
    /// that are gone.
    pub(super) fn hand_over(&mut self, job: Job, started: Started) {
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
}
