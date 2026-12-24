//! Compiles on worker threads, so the thread that answers the editor never waits for one.
//!
//! The cache hands each compile to [`Jobs`] as a [`Job`] and collects its [`Done`] later; after
//! every one the pool calls `wake`, so the server's loop knows to collect. A worker checks under
//! its job's own [`Stop`], which the cache requests when newer text makes the result useless:
//! input the editor sends never stops a compile, only a compile of newer text does.
use std::any::Any;
use std::collections::{BTreeMap, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use jaic::interrupt::Stop;
use jaic::parser::SharedParseReuse;
use jaic::paths::CanonCache;
use jaic::sema::Compiler;
use jaic::target::TargetOs;

use super::closed_syntax::closed_syntax;
use super::compile::find_file;
use super::compile::{Compiled, Mode, Reuse, compile};
use super::{Analysis, Environment, SyntaxOf};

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
    pub(super) stdlib: Arc<super::overlay::StdlibWatch>,
    pub(super) mode: Mode,
    /// Which closed files' syntax diagnostics are made beside the compile.
    pub(super) syntax: Option<SyntaxOf>,
}

impl Job {
    /// Runs the compile on this thread, under whatever stop the thread has installed: `None`
    /// when that stop was requested and the compile is partial.
    pub(super) fn compile(self) -> Option<Compiled> {
        // The buffers it is given are the files the editor has open.
        let open = self.files.clone();
        let mut compiled = compile(
            &self.env,
            &self.root,
            &self.dirs,
            self.files,
            self.os,
            Reuse {
                parses: &self.parses,
                canonical: &self.canonical,
                stdlib: &self.stdlib,
            },
            self.mode,
        )
        .filter(|_| !jaic::interrupt::fired())?;

        if let Some(of) = &self.syntax {
            let compilers = std::iter::once(&compiled.compiler)
                .chain(compiled.others.iter().map(|p| &p.compiler));

            compiled.closed_syntax = closed_syntax(compilers, &open, &self.root, of);
        }

        // Suggestions for the errors of an edit look names up in the library's index. It is
        // made here, where nothing waits for it, once for the server and not at the first
        // publication of an error.
        compiled.compiler.ide_prepare_name_suggestions();
        // The library's units this compile read from source are kept for the next one, made from
        // this compile, which has declared them with what they load: no compile of their own.
        compiled.compiler.fill_unit_cache(&compiled.errors);

        let compilers =
            std::iter::once(&compiled.compiler).chain(compiled.others.iter().map(|p| &p.compiler));

        compiled.calls = open_calls(compilers, open.keys());
        compiled.parses = super::parses::parses(&open);

        Some(compiled)
    }
}

/// The calls resolved in each of `open`, from the first program that compiled it: the root's
/// own, then the ones its metaprogram built.
pub(super) fn open_calls<'a, 'c>(
    compilers: impl Iterator<Item = &'c Compiler> + Clone,
    open: impl Iterator<Item = &'a PathBuf>,
) -> BTreeMap<PathBuf, Arc<crate::hierarchy::FileCalls>> {
    open.filter_map(|path| {
        let calls = compilers.clone().find_map(|compiler| {
            crate::hierarchy::file_calls(compiler, find_file(compiler, path)?)
        })?;

        Some((path.clone(), Arc::new(calls)))
    })
    .collect()
}

/// What a worker is asked to do.
pub(super) enum Work {
    Compile(Box<Job>),
    /// The lints of these groups of files (`Analysis::warm_lints`), on an analysis lent to the
    /// worker and settled first; it comes back, linted as far as it got, whether stopped or
    /// not.
    Lint(Box<Analysis>, Vec<(jailint::config::Config, Vec<PathBuf>)>),
}

/// What a worker did.
pub(super) enum Output {
    /// `None`: stopped before it was done.
    Compiled(Option<Box<Compiled>>),
    /// Whether its spans could be moved to the text now (`settle`): if not, it answers for no
    /// text.
    Linted(Box<Analysis>, bool),
    /// The job panicked, with this payload.
    Panicked(Box<dyn Any + Send>),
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
    /// Work left for when nothing else wants the workers, such as the lints of files nobody
    /// has open. A lint job of this kind gives way to any other job that finds no worker free:
    /// it comes back as if stopped, with the lints it made kept. A compile of this kind
    /// finishes, so nothing is thrown away.
    Spare,
}

impl Priority {
    fn rank(self) -> u8 {
        match self {
            Priority::Urgent => 0,
            Priority::Idle => 1,
            Priority::Spare => 2,
        }
    }
}

struct Queued {
    id: u64,
    work: Work,
    stop: Arc<Stop>,
    priority: Priority,
}

/// A job a worker has started.
struct Running {
    id: u64,
    stop: Arc<Stop>,
    /// It may give way (`Priority::Spare` lints).
    yields: bool,
    yielded: bool,
}

#[derive(Default)]
struct Queue {
    jobs: VecDeque<Queued>,
    running: Vec<Running>,
    /// Workers waiting for a job.
    idle: usize,
    closed: bool,
}

impl Queue {
    /// Asks a running job that gives way to stop: the first that has not been asked yet.
    fn make_way(&mut self) {
        if let Some(running) = self.running.iter_mut().find(|r| r.yields && !r.yielded) {
            running.yielded = true;
            running.stop.request(true);
        }
    }
}

struct Shared {
    queue: Mutex<Queue>,
    ready: Condvar,
    /// The next job panics (`Jobs::debug_panic_next`).
    panic_next: AtomicBool,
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
            panic_next: AtomicBool::new(false),
        });
        let (sender, done) = channel();

        // Compiles give way to the editor's thread, and so do the threads they start.
        jaic::priority::background();

        for n in 0..WORKERS {
            let shared = Arc::clone(&shared);
            let sender = sender.clone();
            let wake = Arc::clone(&wake);

            // Type checking recurses on the syntax tree: the compiler's stack, as `jaic` has.
            std::thread::Builder::new()
                .name(format!("jailsp-compile-{n}"))
                .stack_size(1 << 30)
                .spawn(move || {
                    jaic::priority::lower();
                    work(&shared, &sender, &*wake);
                })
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
        let at = queue
            .jobs
            .iter()
            .position(|q| q.priority.rank() > priority.rank())
            .unwrap_or(queue.jobs.len());


        queue.jobs.insert(
            at,
            Queued {
                id,
                work,
                stop,
                priority,
            },
        );

        // More jobs that do not give way than workers waiting: one more that does gives way.
        let wanting = queue
            .jobs
            .iter()
            .filter(|q| q.priority != Priority::Spare)
            .count();

        if priority != Priority::Spare && wanting > queue.idle {
            queue.make_way();
        }

        self.shared.ready.notify_one();
    }

    /// A debug build panics in the next job a worker starts, to test what a panic there does.
    pub(super) fn debug_panic_next(&self) {
        self.shared.panic_next.store(true, Ordering::Relaxed);
    }

    /// Takes job `id` back: its work when it had not started; else `None`, and a job that gives
    /// way is asked to (its `Done` comes as usual).
    pub(super) fn recall(&self, id: u64) -> Option<Work> {
        let mut queue = self.shared.queue();

        if let Some(at) = queue.jobs.iter().position(|q| q.id == id) {
            return queue.jobs.remove(at).map(|q| q.work);
        }

        if let Some(running) = queue.running.iter_mut().find(|r| r.id == id && r.yields) {
            running.yielded = true;
            running.stop.request(true);
        }

        None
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
                    queue.running.push(Running {
                        id: next.id,
                        stop: Arc::clone(&next.stop),
                        yields: next.priority == Priority::Spare
                            && matches!(next.work, Work::Lint(..)),
                        yielded: false,
                    });
                    break next;
                }

                queue.idle += 1;
                queue = shared
                    .ready
                    .wait(queue)
                    .unwrap_or_else(PoisonError::into_inner);
                queue.idle -= 1;
            }
        };

        let began = Instant::now();
        let panic = cfg!(debug_assertions) && shared.panic_next.swap(false, Ordering::Relaxed);
        // A panic is the job's result, so what waits for it learns of it and the worker lives on.
        let output = catch_unwind(AssertUnwindSafe(|| {
            assert!(!panic, "requested of a worker");
            run(work, &stop)
        }))
        .unwrap_or_else(|panic| {
            // `under` did not get to take these off the thread.
            jaic::interrupt::disarm();
            jaic::interrupt::install(None);
            Output::Panicked(panic)
        });
        let seconds = began.elapsed().as_secs_f64();

        shared.queue().running.retain(|r| r.id != id);
        let finished = Done {
            id,
            output,
            seconds,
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
            let _named = jaic::progress::work("checking lints");
            let settled = super::cache::settle(&mut analysis);

            if settled && !stop.requested() {
                under(stop, || analysis.warm_lints(&groups));
            }

            Output::Linted(analysis, settled)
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
