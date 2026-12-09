//! Compiles on worker threads, so the thread that answers the editor never waits for one.
//!
//! The cache hands each compile to [`Jobs`] as a [`Job`] and collects its [`Done`] later; after
//! every one the pool calls `wake`, so the server's loop knows to collect. A worker checks under
//! its job's own [`Stop`], which the cache requests when newer text makes the result useless:
//! input the editor sends never stops a compile, only a compile of newer text does.
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use jaic::interrupt::Stop;
use jaic::parser::SharedParseReuse;
use jaic::paths::CanonCache;
use jaic::target::TargetOs;

use super::compile::{Compiled, Mode, Reuse, compile};
use super::{Analysis, Environment};

/// Worker threads. Two: an edit's compile does not wait behind the one indexing a program.
const WORKERS: usize = 2;

/// One compile, with everything it reads.
pub(super) struct Job {
    pub(super) env: Environment,
    pub(super) root: PathBuf,
    pub(super) dirs: Vec<PathBuf>,
    pub(super) files: BTreeMap<PathBuf, Arc<[u8]>>,
    pub(super) os: Option<TargetOs>,
    pub(super) parses: SharedParseReuse,
    pub(super) canonical: Arc<CanonCache>,
    pub(super) mode: Mode,
}

impl Job {
    /// Runs the compile on this thread, under whatever stop the thread has installed: `None`
    /// when that stop was requested and the compile is partial.
    pub(super) fn compile(self) -> Option<Compiled> {
        compile(
            &self.env,
            &self.root,
            &self.dirs,
            self.files,
            self.os,
            Reuse {
                parses: &self.parses,
                canonical: &self.canonical,
            },
            self.mode,
        )
        .filter(|_| !jaic::interrupt::fired())
    }
}

/// What a worker is asked to do.
pub(super) enum Work {
    Compile(Job),
    /// The lints of these groups of files (`Analysis::warm_lints`), on an analysis lent to the
    /// worker; it comes back, linted as far as it got, whether stopped or not.
    Lint(Box<Analysis>, Vec<(jailint::config::Config, Vec<PathBuf>)>),
}

/// What a worker did.
pub(super) enum Output {
    /// `None`: stopped before it was done.
    Compiled(Option<Box<Compiled>>),
    Linted(Box<Analysis>),
}

/// A finished job.
pub(super) struct Done {
    pub(super) id: u64,
    pub(super) output: Output,
    pub(super) seconds: f64,
}

/// How soon a job is wanted.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Priority {
    /// An open document's check: before any idle job that has not started.
    Urgent,
    /// Work nobody waits for, such as indexing the workspace.
    Idle,
}

struct Queued {
    id: u64,
    work: Work,
    stop: Arc<Stop>,
    priority: Priority,
}

#[derive(Default)]
struct Queue {
    jobs: VecDeque<Queued>,
    closed: bool,
}

struct Shared {
    queue: Mutex<Queue>,
    ready: Condvar,
}

impl Shared {
    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The worker threads and the jobs waiting for them. Dropping it lets the workers finish the
/// job in hand and end.
pub(crate) struct Jobs {
    shared: Arc<Shared>,
    done: Receiver<Done>,
}

impl Jobs {
    /// Starts the workers; `wake` is called on a worker after each job it finishes.
    pub(crate) fn new(wake: Arc<dyn Fn() + Send + Sync>) -> Jobs {
        let shared = Arc::new(Shared {
            queue: Mutex::default(),
            ready: Condvar::new(),
        });
        let (sender, done) = channel();

        for n in 0..WORKERS {
            let shared = Arc::clone(&shared);
            let sender = sender.clone();
            let wake = Arc::clone(&wake);

            // Type checking recurses on the syntax tree: the compiler's stack, as `jaic` has.
            std::thread::Builder::new()
                .name(format!("jailsp-compile-{n}"))
                .stack_size(1 << 30)
                .spawn(move || work(&shared, &sender, &*wake))
                .expect("a compile worker thread starts");
        }

        Jobs {
            shared,
            done,
        }
    }

    /// Queues `work`, whose `Done` carries `id`; requesting `stop` drops a compile that has not
    /// started, else stops it.
    pub(super) fn submit(&self, id: u64, work: Work, stop: Arc<Stop>, priority: Priority) {
        let mut queue = self.shared.queue();
        let at = match priority {
            Priority::Urgent => queue
                .jobs
                .iter()
                .position(|q| q.priority == Priority::Idle)
                .unwrap_or(queue.jobs.len()),
            Priority::Idle => queue.jobs.len(),
        };

        queue.jobs.insert(
            at,
            Queued {
                id,
                work,
                stop,
                priority,
            },
        );
        self.shared.ready.notify_one();
    }

    /// The jobs finished since the last call.
    pub(super) fn finished(&self) -> impl Iterator<Item = Done> + '_ {
        self.done.try_iter()
    }
}

impl Drop for Jobs {
    fn drop(&mut self) {
        let mut queue = self.shared.queue();

        queue.closed = true;

        for queued in &queue.jobs {
            queued.stop.request(true);
        }

        self.shared.ready.notify_all();
    }
}

fn work(shared: &Shared, done: &Sender<Done>, wake: &(dyn Fn() + Send + Sync)) {
    loop {
        let Queued {
            id,
            work,
            stop,
            ..
        } = {
            let mut queue = shared.queue();

            loop {
                if queue.closed {
                    return;
                }

                if let Some(next) = queue.jobs.pop_front() {
                    break next;
                }

                queue = shared
                    .ready
                    .wait(queue)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        };
        let began = Instant::now();
        let output = run(work, &stop);
        let finished = Done {
            id,
            output,
            seconds: began.elapsed().as_secs_f64(),
        };

        if done.send(finished).is_err() {
            return;
        }

        wake();
    }
}

/// Does `work` under `stop`.
fn run(work: Work, stop: &Arc<Stop>) -> Output {
    match work {
        Work::Compile(job) => {
            let compiled = if stop.requested() {
                None
            } else {
                under(stop, || job.compile())
            };

            // Finished after newer text superseded it: dropped here, where its time to free
            // costs the editor nothing.
            Output::Compiled(compiled.filter(|_| !stop.requested()).map(Box::new))
        }
        Work::Lint(mut analysis, groups) => {
            if !stop.requested() {
                under(stop, || analysis.warm_lints(&groups));
            }

            Output::Linted(analysis)
        }
    }
}

/// `f`, checking under `stop`.
fn under<T>(stop: &Arc<Stop>, f: impl FnOnce() -> T) -> T {
    jaic::interrupt::install(Some(Arc::clone(stop)));
    jaic::interrupt::arm();
    let out = f();

    jaic::interrupt::disarm();
    jaic::interrupt::install(None);
    out
}
