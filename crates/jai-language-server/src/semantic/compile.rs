//! Running a compile for an analysis.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jaic::build::WorkspaceObserver;
use jaic::diagnostics::Code;
use jaic::fxhash::HashMap;
use jaic::ide::lint_compile::{CheckLimits, LintCompile, LintRoot, LintSetup};
use jaic::ide::{IdeFacts, IdeRoot};
use jaic::interp::SandboxHost;
use jaic::sema::{Compiler, SharedFs};
use jaic::shared::Shared;
use jaic::source::FileId;
use jaic::target::TargetOs;

use super::overlay::{OverlayFs, Reads};
use super::{BuildFacts, BuiltProgram, Environment};

/// `path`'s id among the files `compiler` compiled.
pub(super) fn find_file(compiler: &Compiler, path: &Path) -> Option<FileId> {
    find_files(compiler, std::slice::from_ref(&path)).pop()
}

/// The ids of those of `paths` that `compiler` compiled, in their order. A path spelled another
/// way than the compiler's is matched by identity, which is worked out once for all of them.
pub(super) fn find_files(compiler: &Compiler, paths: &[impl AsRef<Path>]) -> Vec<FileId> {
    let files = || {
        (0..compiler.src.sources.len() as u32)
            .map(FileId)
            .filter_map(|f| Some((compiler.src.sources.get(f).path.as_file()?, f)))
    };
    let mut spelled: HashMap<&Path, FileId> = HashMap::default();

    for (path, file) in files() {
        spelled.entry(path).or_insert(file);
    }

    let mut identities: Option<HashMap<PathBuf, FileId>> = None;

    paths
        .iter()
        .filter_map(|path| {
            let path = path.as_ref();

            spelled.get(path).copied().or_else(|| {
                let identities = identities.get_or_insert_with(|| {
                    let mut known = HashMap::default();

                    for (path, file) in files() {
                        known.entry(compiler.src.fs.canonical(path)).or_insert(file);
                    }

                    known
                });

                identities.get(&compiler.src.fs.canonical(path)).copied()
            })
        })
        .collect()
}

/// The editor facts a compile records for the files under `root`, its compile-time output
/// going to `host`, with what jailint needs (expression types, casts, uses) when `lint`.
fn editor_facts(
    root: &Path,
    open: &[PathBuf],
    host: &Shared<SandboxHost>,
    lint: bool,
    untrusted: bool,
) -> IdeFacts {
    let mut facts = IdeFacts::new(vec![IdeRoot::under(root)]).with_files(open.to_vec());

    facts.output = Some(host.clone());
    facts.lint = lint;
    facts.untrusted = untrusted;
    facts
}

/// Gives each compiler a metaprogram creates editor facts, and keeps it when it is done.
struct Built {
    /// What `add_build_file` / `add_build_string` added, by workspace.
    added: Shared<BTreeMap<i64, Vec<jaic::sema::ProgramSource>>>,
    root: PathBuf,
    open: Vec<PathBuf>,
    host: Shared<SandboxHost>,
    lint: bool,
    untrusted: bool,
    /// Each program that is done, and whether it failed. Nothing can be added to it any more.
    done: Shared<Vec<(Compiler, bool)>>,
}

impl WorkspaceObserver for Built {
    fn created(&mut self, compiler: &mut Compiler) {
        compiler.ed.record(editor_facts(
            &self.root,
            &self.open,
            &self.host,
            self.lint,
            self.untrusted,
        ));
    }

    fn finished(&mut self, compiler: Box<Compiler>, failed: bool) {
        self.done.borrow_mut().push((*compiler, failed));
    }

    fn source_added(&mut self, workspace: i64, source: &jaic::sema::ProgramSource) {
        self.added
            .borrow_mut()
            .entry(workspace)
            .or_default()
            .push(source.clone());
    }
}

/// Where the notes of an error are, `place` giving a span's place in the text. The same error
/// from two instances of a polymorphic procedure differs in the note that says where each was
/// made: the report keeps the lowest of these, not whichever body the compile checked first. One
/// without notes is last, for it says less.
pub(super) fn notes_place(
    error: &jaic::diagnostics::Diagnostic,
    place: impl Fn(jaic::source::Span) -> jaic::source::Span,
) -> (bool, Vec<(u32, u32, u32)>) {
    let places = error.notes.iter().map(|(span, _)| {
        let span = place(*span);

        (span.file.0, span.start, span.end)
    });

    (error.notes.is_empty(), places.collect())
}

/// After a compile: its errors (the first it stopped at, then the independent ones among the
/// declarations and bodies it did not get to), with every body checked and the polymorphs
/// nothing called sketched.
fn check_rest(
    compiler: &mut Compiler,
    stopped_at: Vec<jaic::diagnostics::Diagnostic>,
) -> Vec<jaic::diagnostics::Diagnostic> {
    let mut errors: Vec<jaic::diagnostics::Diagnostic> = Vec::new();
    let mut at: HashMap<_, usize> = HashMap::default();

    for e in stopped_at.into_iter().chain(compiler.ide_check_all()) {
        if let Some(&i) = at.get(&(e.span, e.message.clone())) {
            if notes_place(&e, |span| span) < notes_place(&errors[i], |span| span) {
                errors[i] = e;
            }
        } else {
            at.insert((e.span, e.message.clone()), errors.len());
            errors.push(e);
        }
    }

    compiler.ide_sketch_polymorphs();
    errors
}

/// Without the errors that only say compile-time code was not run (an untrusted workspace, or a
/// foreign procedure the editor's sandbox does not provide, which a build runs for real) or could
/// not know its result (a pending or unavailable compile-time service): what it would have
/// produced is unknown, not wrong. Code a `#insert` would have generated
/// may declare any name, so a file that has one refused cannot report names as unknown.
fn known(
    compiler: &Compiler,
    mut errors: Vec<jaic::diagnostics::Diagnostic>,
) -> Vec<jaic::diagnostics::Diagnostic> {
    let refused = |file: FileId| {
        compiler
            .ed
            .facts()
            .is_some_and(|ide| ide.refused.iter().any(|s| s.file == file))
            && compiler
                .src
                .sources
                .get(file)
                .text
                .contains(jaic::lexicon::spelled::INSERT)
    };

    errors.retain(|e| {
        !(e.code.is_unknown_result() || (e.code == Code::UnknownIdentifier && refused(e.span.file)))
    });
    errors
}

/// Whether `text` uses the directive `#module_parameters` (a mention in a comment or string
/// does not make a file a module).
fn writes_module_parameters(text: &str) -> bool {
    if !text.contains(jaic::lexicon::spelled::MODULE_PARAMETERS) {
        return false;
    }

    jaic::lexer::Lexed::new(FileId(0), text)
        .tokens
        .iter()
        .any(|t| t.tok.directive() == Some(jaic::lexicon::directive::MODULE_PARAMETERS))
}

/// The first line of `root`, or the start of the first file when it was not loaded.
fn first_line(compiler: &Compiler, root: &Path) -> jaic::source::Span {
    let Some(file) = find_file(compiler, root) else {
        return jaic::source::Span::new(FileId(0), 0, 0);
    };
    let text = &compiler.src.sources.get(file).text;

    jaic::source::Span::new(file, 0, text.find('\n').unwrap_or(text.len()))
}

/// A program a compile's metaprogram built, checked.
pub(super) struct Checked {
    pub(super) compiler: Compiler,
    pub(super) errors: Vec<jaic::diagnostics::Diagnostic>,
}

/// What one compile produced.
pub(super) struct Compiled {
    pub(super) compiler: Compiler,
    pub(super) errors: Vec<jaic::diagnostics::Diagnostic>,
    /// The programs its metaprogram built.
    pub(super) others: Vec<Checked>,
    /// What the metaprogram did, when it ran to the end.
    pub(super) facts: Option<BuildFacts>,
    /// The wall-clock limit passed: what the compile found is partial.
    pub(super) stopped: bool,
    /// The paths it asked about (and later queries ask about).
    pub(super) reads: Shared<Reads>,
    /// The syntax diagnostics of the closed workspace files it read, when asked for.
    pub(super) closed_syntax: BTreeMap<PathBuf, Arc<super::ClosedSyntax>>,
    /// The calls resolved in each open file, for call hierarchy.
    pub(super) calls: BTreeMap<PathBuf, Arc<crate::hierarchy::FileCalls>>,
    /// Every open file parses (`parses::parses`), worked out beside the compile.
    pub(super) parses: bool,
}

/// How much a compile is trusted and how far it may run compile-time code.
#[derive(Clone, Copy)]
pub(super) struct Mode {
    pub(super) untrusted: bool,
    /// See `Cache::run_in_editor`.
    pub(super) run_in_editor: bool,
    /// Leave the standard library's unobservable procedure bodies unchecked
    /// (`jaic::sema::Options::defer_library_bodies`); not while a library file is open.
    pub(super) defer_library_bodies: bool,
    pub(super) limits: CheckLimits,
    /// Make the compile's memory its own, freed with it (see `crate::region`). For a compile
    /// that is retired soon: a compile kept for an open document keeps the blocks its own work
    /// freed, which nothing else may take, so it is made among the system allocator's.
    pub(super) region: bool,
}

/// What every compile of a session shares: the parsed files (most are the same from one
/// compile to the next) and the canonical forms of the paths asked about.
pub(super) struct Reuse<'a> {
    pub(super) parses: &'a jaic::parser::SharedParseReuse,
    pub(super) canonical: &'a Arc<jaic::paths::CanonCache>,
    pub(super) stdlib: &'a Arc<super::overlay::StdlibWatch>,
}

/// Compile `root` with `files` over the environment's file system.
pub(super) fn compile(
    env: &Environment,
    root: &Path,
    dirs: &[PathBuf],
    files: BTreeMap<PathBuf, Arc<[u8]>>,
    os: Option<TargetOs>,
    reuse: Reuse,
    mode: Mode,
) -> Option<Compiled> {
    // Everything this compile makes is its own, apart from what it keeps for later compiles
    // (see `jaic::placement`) and what it hands to the session below; its memory goes back to
    // the system when the compile is dropped.
    crate::region::register_home();
    let _region = mode.region.then(crate::region::enter);
    let Reuse {
        parses,
        canonical,
        stdlib,
    } = reuse;
    let Mode {
        untrusted,
        run_in_editor,
        defer_library_bodies,
        limits,
        region: _,
    } = mode;
    let dir = root.parent().map_or_default(Path::to_path_buf);
    let open: Vec<PathBuf> = files.keys().cloned().collect();
    let options = || {
        let mut options = (env.options)(root);

        jaic::project::add_import_dirs(&mut options.import_paths, dirs);
        // The target `jaic -check -os <os>` would use.
        jaic::target::select_os_cpu(&mut options, os, None);
        options.unit_cache = Some(super::units::shared());
        // A library file the user has open is checked whole: its own bodies are what they ask
        // about.
        options.defer_library_bodies = defer_library_bodies
            && !options.stdlib_root().is_some_and(|stdlib| {
                let stdlib = canonical.identity(&*env.fs, stdlib);
                open.iter().any(|path| path.starts_with(&stdlib))
            });
        options
    };
    // A module's `module.jai` is checked as the module a program imports, not as a program:
    // `#module_parameters` and the parameters' values only exist there.
    let mut files = files;
    let declares_parameters = files
        .iter()
        .find(|(path, _)| path.as_path() == canonical.identity(&*env.fs, root))
        .is_some_and(|(_, text)| writes_module_parameters(&String::from_utf8_lossy(text)));
    let stub = jaic::project::module_import(
        root,
        &options().import_paths,
        declares_parameters,
        &|path| canonical.identity(&*env.fs, path),
    )
    .map(|(import, folder)| {
        let stub = jaic::project::module_root_stub(&folder);

        files.insert(
            canonical.identity(&*env.fs, &stub),
            Arc::from(jaic::project::module_root_stub_text(&import).into_bytes()),
        );
        stub
    });
    let reads = Shared::<Reads>::default();

    let made = options();

    if let Some(root) = made.stdlib_root() {
        stdlib.watch(canonical.identity(&*env.fs, root));

        for folder in jaic::sema::Libraries::new(&made).folders() {
            stdlib.watch(canonical.identity(&*env.fs, &folder));
        }
    }

    let fs: SharedFs = Arc::new(OverlayFs {
        stdlib: stdlib.clone(),
        base: env.fs.clone(),
        dir: dir.clone(),
        files,
        canonical: canonical.clone(),
        reads: reads.clone(),
    });
    // Trusted compile-time code may ask services and read the real environment (a database
    // URL, say); the rest of the sandbox stays.
    let host = Shared::new(SandboxHost::with_files(fs.clone(), &dir.to_string_lossy()));

    // Reading the clock is harmless, so the editor shows the real time (a `#run` that reads it
    // is a snapshot of its last evaluation; the hover says so).
    {
        let mut host = host.borrow_mut();

        host.wall_clock = Some(jaic::interp::host_wall_clock);
        host.steady_clock = Some(jaic::interp::host_steady_clock);
    }
    // However the check ends (finished, or stopped for a newer request), every interpreter on
    // the host is closed and what compile-time code left allocated goes with it.
    let _release = ReleaseHostMemory(host.clone());

    if !untrusted && run_in_editor {
        let mut host = host.borrow_mut();

        host.services.clone_from(&env.services);
        host.environment = Some(jaic::interp::host_variable);
        // Programs the code starts run for real, on the host's own descriptors and with a time
        // limit and an output cap (`sandbox/children.rs`).
        host.run_processes = true;
    }

    // Spelled like the compiler's source paths, which come through the overlay's keys.
    let dir_key = canonical.identity(&*env.fs, &dir);
    // A compile for another target only answers hover and definition: lints come from the
    // environment's own.
    let lint = os.is_none();
    let built = Shared::new(Vec::new());
    let added = Shared::new(BTreeMap::new());
    // Metaprograms may compile other programs (`compiler_create_workspace`): those are checked
    // the same way, with no output and the same host, and their compile-time code is bounded
    // by the same limits.
    // Each dependency's own folders and routed copies, as the build passes them.
    let mut compiler_options = options();

    // An unreadable `jacket.toml` was already reported when the import folders were found
    // (`modules.rs`), so the compile goes on without per-package folders.
    (compiler_options.package_imports, compiler_options.bindings) =
        crate::dependencies::package_roots(&*fs, root).unwrap_or_default();
    let mut started = LintCompile::start(LintSetup {
        fs: fs.clone(),
        options: compiler_options,
        host: host.clone(),
        observer: Some(Box::new(Built {
            added: added.clone(),
            root: dir_key.clone(),
            open: open.clone(),
            host: host.clone(),
            lint,
            untrusted,
            done: built.clone(),
        })),
        report: Box::new(|_, _| {}),
        limits,
    });

    started
        .compiler
        .ed
        .record(editor_facts(&dir_key, &open, &host, lint, untrusted));
    let number = parses.begin();

    started.compiler.ed.parse_reuse = Some((parses.clone(), number));
    let lint_root = match &stub {
        Some(stub) => LintRoot::Module {
            entry: root,
            stub,
        },
        None => LintRoot::Program(root),
    };
    let errors = started
        .compile(lint_root, &[])
        .err()
        .into_iter()
        .map(|e| *e)
        .collect::<Vec<_>>();

    // Stopped for a newer request (see `jaic::interrupt`): what is left of the check is not
    // worth finishing, and the caller discards it.
    if jaic::interrupt::fired() {
        return None;
    }

    // A metaprogram that failed or ran out of budget did not finish what it did: its facts
    // would be a prefix of the real ones.
    let ran_to_the_end = errors.is_empty();

    // Workspaces no message loop drove compile once the metaprogram is done, as in a build.
    // Their stopping error is in their own facts, so the message here adds nothing.
    if errors.is_empty() {
        let _ = started.finish_workspaces();
    }

    let mut compiler = *started.compiler;

    // Workspaces kept for `get_type_table` after they completed go to the observer now.
    if let Some(workspaces) = compiler.ct.interp.workspaces() {
        jaic::build::hand_over_kept(&workspaces);
    }

    let errors = check_rest(&mut compiler, errors);

    if jaic::interrupt::fired() {
        return None;
    }

    let errors = known(&compiler, errors);
    // The wall-clock limit passed: the compile-time code that ran into it said nothing (its
    // result is unknown, not wrong), and this is the one notice that results are partial.
    // The limit bounds the check; hovers over its result evaluate what it left lazily, however
    // long after.
    let stopped = jaic::ide::lint_compile::end_check(&host);

    if stopped {
        let notice = limits.stopped_notice(first_line(&compiler, root));

        compiler.diag.warnings.push(notice);
    }

    // What the compile was handed, `dirs` included: a build file that passes its own workspace's
    // `import_path` on to the program it creates (`jacket.toml`'s folders among them) did not add
    // those, and the next run is handed them again.
    let base_paths = options().import_paths;
    let mut recorded: Vec<(i64, BuiltProgram)> = Vec::new();
    let mut a_program_failed = false;
    let exited = compiler.ed.exited.get();
    let mut others: Vec<Checked> = built
        .take()
        .into_iter()
        .map(|(mut compiler, failed)| {
            let id = compiler.meta.workspace;

            let mut program = BuiltProgram::default();

            for source in added.borrow().get(&id).into_iter().flatten() {
                match source {
                    jaic::sema::ProgramSource::File(path) => {
                        program.files.push(canonical.identity(&*env.fs, path));
                    }
                    _ => program.strings += 1,
                }
            }

            program.import_dirs = compiler
                .options
                .import_paths
                .iter()
                .filter(|p| !base_paths.contains(p))
                .map(|p| canonical.identity(&*env.fs, p))
                .collect();
            recorded.push((id, program));
            // A build program that did not finish may never have added all of a program's code:
            // any name it would have generated is unknown, not missing, so what the checks of
            // that program find is not reported. Unless the build ended itself because the
            // program failed (`exit`): there is nothing more it meant to add.
            let gave_up = exited && failed;

            a_program_failed |= gave_up;

            let errors = check_rest(&mut compiler, Vec::new());
            let errors = if stopped || !(ran_to_the_end || gave_up) {
                Vec::new()
            } else {
                known(&compiler, errors)
            };

            Checked {
                compiler,
                errors,
            }
        })
        .collect();

    // A note and the compile-time code that read it are usually in different programs.
    jaic::ide::share_note_reads(
        &mut std::iter::once(&mut compiler)
            .chain(others.iter_mut().map(|p| &mut p.compiler))
            .collect::<Vec<_>>(),
    );
    // Compile-time code is over once everything is checked. Each program holds the build
    // state, which would otherwise outlive the compile by hundreds of MB.
    // Nothing runs the lowered bodies either: hovers and lints answer from the facts.
    // Lints still need which procedures only compile-time code reaches.
    jailint::facts::retain_compile_time_reach(&mut compiler);
    compiler.release_build_state();
    compiler.release_lowered_code();

    for other in &mut others {
        jailint::facts::retain_compile_time_reach(&mut other.compiler);
        other.compiler.release_build_state();
        other.compiler.release_lowered_code();
    }

    recorded.sort_by_key(|(id, _)| *id);
    let facts = ((ran_to_the_end || a_program_failed) && !stopped).then(|| {
        crate::region::outside(|| BuildFacts {
            // Copies: the paths of `recorded` were made among this compile's blocks.
            programs: recorded.iter().map(|(_, p)| p.clone()).collect(),
            complete: ran_to_the_end,
            sources: std::iter::once(&compiler)
                .chain(others.iter().map(|p| &p.compiler))
                .flat_map(|compiler| {
                    (0..compiler.src.sources.len() as u32).filter_map(|id| {
                        let source = compiler.src.sources.get(FileId(id));

                        source.path.as_file().map(|path| {
                            (
                                canonical.identity(&*env.fs, path),
                                super::text_hash(source.text.as_bytes()),
                            )
                        })
                    })
                })
                .collect(),
            dependencies: reads.borrow().clone(),
            checked: 0,
        })
    });

    Some(Compiled {
        compiler,
        errors,
        others,
        facts,
        stopped,
        reads,
        closed_syntax: BTreeMap::new(),
        calls: BTreeMap::new(),
        parses: false,
    })
}

/// Frees what compile-time code left allocated on a sandbox host when the check that used it is
/// over, on every path out of it.
struct ReleaseHostMemory(Shared<SandboxHost>);

impl Drop for ReleaseHostMemory {
    fn drop(&mut self) {
        self.0.borrow_mut().release_memory();
    }
}
