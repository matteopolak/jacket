//! Compile one root with lint facts, or for the platform-leak pass.
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

use jaic::build::{SharedWorkspaces, WorkspaceObserver};
use jaic::ide::IdeRoot;
use jaic::ide::lint_compile::{LintCompile, LintRoot, LintSetup};
use jaic::interp::SandboxHost;
use jaic::parser::SharedParseReuse;
use jaic::paths::CanonCache;
use jaic::project::{Program, Root};
use jaic::sema::{Compiler, ProgramSource, SharedFs};
use jaic::shared::Shared;
use jaic::target::{TargetCpu, TargetOs};

use super::Options;
use super::plan::canonical;
use super::rooted_fs::RootedFs;

/// What the roots of one run share: files parsed once, and where paths resolve to. Nothing in
/// them changes while a run lints, so a root may take what another found.
#[derive(Clone, Default)]
pub(super) struct RunCaches {
    pub(super) parses: SharedParseReuse,
    pub(super) resolved: Arc<CanonCache>,
}

/// Compilers of finished workspaces, with whether each failed.
pub(super) type Finished = Shared<Vec<(Box<Compiler>, bool)>>;

/// Collects the compilers of the workspaces a metaprogram creates, with lint facts on.
struct Collect {
    roots: Vec<IdeRoot>,
    /// Record lint facts; otherwise keep going past failing `#assert`s.
    lint: bool,
    done: Finished,
}

impl WorkspaceObserver for Collect {
    fn created(&mut self, compiler: &mut Compiler) {
        if self.lint {
            record_for_one_run(compiler, self.roots.clone());
        } else {
            compiler.keep_going_past_failures();
            compiler.record_run_calls();
        }
    }

    fn finished(&mut self, compiler: Box<Compiler>, failed: bool) {
        self.done.borrow_mut().push((compiler, failed));
    }
}

/// Lint facts for a compile that is linted once and dropped: nothing edits it, so it does not
/// keep what taking facts back needs.
fn record_for_one_run(compiler: &mut Compiler, roots: Vec<IdeRoot>) {
    crate::facts::enable(compiler, roots);

    if let Some(facts) = compiler.ed.facts_mut() {
        facts.index_owners_when_asked();
    }
}

/// A root's compiler after compiling, with the workspaces its metaprogram created.
pub(super) struct Compiled {
    pub(super) compiler: Box<Compiler>,
    pub(super) workspaces: SharedWorkspaces,
    pub(super) done: Finished,
    pub(super) reports: Shared<Vec<String>>,
    /// The first error of the root's own compile, as text.
    pub(super) error: Option<String>,
    /// The same error as the compiler reported it.
    pub(super) stopping: Option<Box<jaic::diagnostics::Diagnostic>>,
    /// The host of every compiler of the root, which knows when the wall-clock limit passed.
    pub(super) host: Shared<SandboxHost>,
    /// A unit test file that was compiled with `#load`s of its siblings appended, and the
    /// length of its own text: the compiler's text of the file is longer than the file.
    pub(super) appended: Option<(PathBuf, usize)>,
}

/// Compile `root` for `os` and `cpu` (the options' own when `None`). With a
/// `report` set the compile records lint facts for those files; without one it records every
/// failing `#assert` instead of stopping at the first and records no lint facts. Roots that
/// record lint facts take files already parsed by others from `parses`.
pub(super) fn compile_root(
    program: &Program,
    options: &Options,
    (os, cpu): (Option<TargetOs>, Option<TargetCpu>),
    report: Option<&BTreeSet<PathBuf>>,
    canon: &CanonCache,
    shared: &RunCaches,
    // Also type-check what nothing in a module root uses, as a compile with `report` does.
    whole: bool,
) -> Compiled {
    let root = &program.root;
    let main_dir = root.main_dir();
    let mut copts = options.compiler_options.clone();

    jaic::target::select_os_cpu(&mut copts, os, cpu);
    // RootedFs resolves program-generated relative paths from the source root. Import
    // directories are invocation configuration, so anchor them before that rebasing.
    // Also anchor nonexistent roots: they must not accidentally find a source-local shadow.
    let mut anchored = program.clone();

    for path in &mut anchored.import_dirs {
        *path = canon.get_or_insert_with(path, canonical);
    }

    copts.use_program(&jaic::sema::NativeFs, &anchored);

    if whole
        && let Root::Module {
            entry, ..
        } = root
    {
        let folder = entry.file_name().is_some_and(|name| name == "module.jai");
        let checked = if folder {
            entry.parent().unwrap_or(entry)
        } else {
            entry
        };

        copts.check_unused_in = Some(canonical(checked));
    }

    let mut overlay: BTreeMap<PathBuf, Arc<[u8]>> = options.overlay.clone();

    let mut appended = None;

    // A unit test file stands for the folder's unit tests that run on the system it is compiled
    // for, as `jacket test` builds them.
    if let Root::Program(entry) = root {
        let host = (
            os.unwrap_or(options.compiler_options.os),
            cpu.unwrap_or(options.compiler_options.cpu),
        );
        let group = super::plan::unit_group(entry, host);

        if group.len() > 1 {
            let mut text = overlay.get(entry).map_or_else(
                || std::fs::read_to_string(entry).unwrap_or_default(),
                |text| String::from_utf8_lossy(text).into_owned(),
            );

            appended = Some((entry.clone(), text.len()));
            text.push('\n');

            for sibling in group.iter().filter(|sibling| *sibling != entry) {
                text.push_str(&format!("#load {:?};\n", sibling.to_string_lossy()));
            }

            overlay.insert(entry.clone(), Arc::from(text.into_bytes()));
        }
    }

    let fs: SharedFs = Arc::new(RootedFs {
        resolved: shared.resolved.clone(),
        base: main_dir.clone(),
        overlay: overlay
            .into_iter()
            .chain(
                root.module_stub()
                    .map(|(path, text)| (path, Arc::from(text.into_bytes()))),
            )
            .collect(),
    });
    let roots: Vec<IdeRoot> =
        report.map_or_else(Vec::new, |r| r.iter().map(IdeRoot::under).collect());
    let lint = report.is_some();
    let done = Finished::default();
    let reports = Shared::<Vec<String>>::default();
    let sink = reports.clone();
    let mut started = LintCompile::start(LintSetup {
        fs: fs.clone(),
        options: copts,
        host: Shared::new(SandboxHost::with_files(
            fs.clone(),
            &main_dir.to_string_lossy(),
        )),
        observer: Some(Box::new(Collect {
            roots: roots.clone(),
            lint,
            done: done.clone(),
        })),
        report: Box::new(move |_, text| sink.borrow_mut().push(text.to_string())),
        limits: options.limits,
    });

    if lint {
        record_for_one_run(&mut started.compiler, roots);

        if let Some(facts) = started.compiler.ed.facts_mut() {
            facts.keep_lexed = true;
        }

        started.compiler.ed.parse_reuse = Some((shared.parses.clone(), shared.parses.begin()));
    } else {
        started.compiler.keep_going_past_failures();
        started.compiler.record_run_calls();
    }

    let extra: Vec<_> = options
        .add_sources
        .iter()
        .cloned()
        .map(ProgramSource::String)
        .collect();
    let stub = root.module_stub().map(|(path, _)| path);
    let lint_root = match (root, &stub) {
        (
            Root::Module {
                entry, ..
            },
            Some(stub),
        ) => LintRoot::Module {
            entry,
            stub,
        },
        (root, _) => LintRoot::Program(root.path()),
    };
    let result = started.compile(lint_root, &extra);

    Compiled {
        compiler: started.compiler,
        workspaces: started.workspaces.clone(),
        done,
        reports,
        error: result.as_ref().err().map(|e| stopping_error(e)),
        stopping: result.err(),
        host: started.host.clone(),
        appended,
    }
}

/// The error that stopped a root's compile, with its text notes and help lines (where a
/// compile-time evaluation ran out of budget, and how to raise it).
fn stopping_error(e: &jaic::diagnostics::Diagnostic) -> String {
    let mut text = e.message.clone();

    for (_, note) in &e.notes {
        text.push_str("\n  note: ");
        text.push_str(note);
    }

    for help in &e.help {
        text.push_str("\n  help: ");
        text.push_str(help);
    }

    text
}
