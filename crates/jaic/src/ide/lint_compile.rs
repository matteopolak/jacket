//! The compile the language server and the linter both run to get facts about a root: the
//! compiler over a file system, a sandbox host for compile-time code, the registry of workspaces
//! a metaprogram creates, and the limits that stop a `#run` that never ends and a check that
//! takes too long. Building it here,
//! once, is what makes a file lint the same in the editor and on the command line; the tools add
//! only what is theirs (their observer of the workspaces, their facts) before compiling.
use std::path::Path;

use crate::build::{BuildEnv, ReportSink, SharedWorkspaces, WorkspaceObserver, Workspaces};
use crate::interp::{SandboxHost, SharedHost};
use crate::sema::{Compiler, Options, ProgramSource, SharedFs};
use crate::shared::Shared;

/// What bounds a check. The person who opens a project sets these (the editor's settings, the
/// linter's command line), never the project: a project must not be able to raise them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CheckLimits {
    /// Steps (loop back-edges, calls and `switch` jumps) one top-level compile-time evaluation may take: a `#run` may loop forever.
    pub eval_steps: u64,
    /// Seconds the whole check may take before it stops with partial results; `None`: no limit.
    /// Polled by the interpreter and between units of checking, so it does not bound latency exactly.
    pub seconds: Option<f64>,
    /// Evaluations that ran at least this many steps are worth showing the cost of.
    pub hint_steps: u64,
}

impl CheckLimits {
    /// The steps one evaluation may take unless told otherwise.
    pub const DEFAULT_EVAL_STEPS: u64 = 100_000_000;
    /// The steps from which an evaluation shows its cost unless told otherwise.
    pub const DEFAULT_HINT_STEPS: u64 = 1_000_000;
    /// The seconds a check may take unless told otherwise: `0`, no limit. Checks run on workers
    /// and a newer edit interrupts them, so a wall clock would only make results depend on the
    /// machine's load; the step budget bounds runaway compile-time code.
    pub const DEFAULT_SECONDS: f64 = 0.0;

    /// The seconds a check may take when no flag or setting says: `JACKET_CHECK_TIME_LIMIT`
    /// when it holds a number (`0`: no limit; CI sets it, as shared runners are too slow and
    /// uneven for a wall-clock limit to mean anything there), `DEFAULT_SECONDS` otherwise.
    pub fn default_seconds() -> f64 {
        Self::env_seconds_set().unwrap_or(Self::DEFAULT_SECONDS)
    }

    /// The seconds `JACKET_CHECK_TIME_LIMIT` holds, or `0` (no limit) when it holds no number:
    /// the default of a batch run, whose results must not depend on the machine's load.
    pub fn env_seconds() -> f64 {
        Self::env_seconds_set().unwrap_or(0.0)
    }

    fn env_seconds_set() -> Option<f64> {
        jacket_config::env::CHECK_TIME_LIMIT
            .get()
            .and_then(|value| value.trim().parse().ok())
    }

    /// `steps` per evaluation (`0`: no limit) and `seconds` per check (`0` or less, or not a
    /// number: no limit); the cost threshold stays at its default.
    pub fn new(steps: u64, seconds: f64) -> Self {
        Self {
            eval_steps: if steps == 0 {
                u64::MAX
            } else {
                steps
            },
            seconds: (seconds > 0.0 && seconds.is_finite()).then_some(seconds),
            ..Self::default()
        }
    }
}

impl Default for CheckLimits {
    fn default() -> Self {
        Self {
            eval_steps: Self::DEFAULT_EVAL_STEPS,
            seconds: Some(Self::default_seconds()).filter(|s| *s > 0.0 && s.is_finite()),
            hint_steps: Self::DEFAULT_HINT_STEPS,
        }
    }
}

impl CheckLimits {
    /// The notice for a check that hit its wall-clock limit, at `span`.
    pub fn stopped_notice(&self, span: crate::source::Span) -> crate::diagnostics::Diagnostic {
        let seconds = self.seconds.unwrap_or_default();

        crate::diagnostics::Diagnostic::new(
            crate::diagnostics::Code::CheckingTimeLimit,
            span,
            format!("checking stopped after {seconds} s; results are partial"),
        )
        .with_help("raise the check time limit to check for longer")
    }
}

/// Whether the check `host` bounds ran into its limit. When it did not, the limit ends there:
/// the check is over, and what runs on the host after it (a lint rule or a hover evaluating
/// what the check left lazily) must not fail for the time that has passed since.
pub fn end_check(host: &Shared<SandboxHost>) -> bool {
    let mut host = host.borrow_mut();
    let stopped = host.has_stopped();

    if !stopped {
        host.end_time_limit();
    }

    stopped
}

/// What a lint compile starts from.
#[derive(Clone, Copy, Debug)]
pub enum LintRoot<'a> {
    /// A program compiled from this file.
    Program(&'a Path),
    /// A module: its entry file and the stub that imports it
    /// ([`crate::project::module_root_stub`]), which the file system must serve.
    Module {
        entry: &'a Path,
        stub: &'a Path,
    },
}

/// A compiler ready to compile one root, with the host and workspaces it shares with the
/// metaprograms it runs.
pub struct LintCompile {
    /// The root's compiler.
    pub compiler: Box<Compiler>,
    /// The workspaces the root's metaprograms create.
    pub workspaces: SharedWorkspaces,
    /// The host of the root's compile-time code and of every workspace's.
    pub host: Shared<SandboxHost>,
    /// What bounds the compile.
    pub limits: CheckLimits,
}

/// What [`LintCompile::start`] needs.
pub struct LintSetup {
    pub fs: SharedFs,
    /// The options of the root's compiler and of the workspaces its metaprogram creates.
    pub options: Options,
    /// The host of the root's compile-time code and of every workspace's.
    pub host: Shared<SandboxHost>,
    /// Sees each workspace compiler as it is made and when it is done.
    pub observer: Option<Box<dyn WorkspaceObserver>>,
    /// Where diagnostics of the workspaces' compilations go.
    pub report: ReportSink,
    /// What bounds the compile.
    pub limits: CheckLimits,
}

impl LintCompile {
    /// Builds the root's compiler and its shared workspaces from `setup`, applying `limits`
    /// (evaluation step budget and wall-clock stop) to the host and compiler. Compiles nothing.
    pub fn start(setup: LintSetup) -> Self {
        let LintSetup {
            fs,
            options,
            host,
            observer,
            report,
            limits,
        } = setup;

        host.borrow_mut().set_file_target(options.os());
        host.borrow_mut().set_cpu(options.cpu());
        let mut options = options;

        options.eval_step_limit = Some(limits.eval_steps);

        if let Some(seconds) = limits.seconds {
            host.borrow_mut()
                .stop_after(std::time::Duration::from_secs_f64(seconds));
        }

        let workspace_host = host.clone();
        let workspaces = Workspaces::new(BuildEnv {
            unwritten_output_hint: None,
            fs: fs.clone(),
            options: options.clone(),
            backend: None,
            command_line: Vec::new(),
            make_host: Box::new(move |os, _| {
                workspace_host.borrow_mut().set_file_target(os);
                Box::new(SharedHost(workspace_host.clone()))
            }),
            report,
            observer,
        });
        let mut compiler = Box::new(Compiler::new(options, fs));

        compiler
            .ct
            .interp
            .set_host(Box::new(SharedHost(host.clone())));
        compiler.ct.interp.step_budget = Some(limits.eval_steps);
        compiler.attach_workspaces(&workspaces);
        Self {
            compiler,
            workspaces,
            host,
            limits,
        }
    }

    /// Whether the wall-clock limit passed and the check stopped early: what it found is
    /// partial, and the one notice for it is [`CheckLimits::stopped_notice`].
    pub fn stopped(&self) -> bool {
        self.host.borrow_mut().has_stopped()
    }

    /// Compile `root`, with `extra` sources in the program's scope.
    pub fn compile(&mut self, root: LintRoot, extra: &[ProgramSource]) -> crate::sema::Result<()> {
        match root {
            LintRoot::Program(path) => {
                let sources: Vec<_> = std::iter::once(ProgramSource::File(path.to_path_buf()))
                    .chain(extra.iter().cloned())
                    .collect();
                self.compiler.compile_sources(&sources)
            }
            LintRoot::Module {
                entry,
                stub,
            } => self.compiler.compile_module_root(entry, stub, extra),
        }
    }

    /// Drive the workspaces no message loop drives to their end, as a build does; their
    /// stopping errors are in their own facts. The first error is returned.
    pub fn finish_workspaces(&mut self) -> Result<(), String> {
        crate::build::finish_all(&self.workspaces, &mut self.compiler.ct.interp.step_budget)
    }
}
