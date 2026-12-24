//! Running a request: the compile, interpret and write steps.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use jacket_config::driver::Driver;
use jaic::build::{BuildEnv, BuildSettings, OutputBackend, OutputType, Workspaces};
use jaic::interp::{NativeHost, SandboxHost, SharedHost};
use jaic::sema::{Compiler, DeadCode, NativeFs, Options, ProgramSource, SharedFs};
use jaic::shared::Shared;
use jaic::target::TargetOs;
use jaic_cli_args::cli::{Cli, Mode};
use jaic_cli_args::options::{NO_MAIN_STATUS, NO_NATIVE_BACKEND_STATUS};
use jaic_cli_args::tuning;

use super::backend::{BuildFailure, NO_NATIVE_BACKEND, build, native_backend};
use super::leak::{FreeWhenNeeded, LeakOnExit, flush_sandbox};
use super::native_paths::native_lib_dirs;
use super::parse::{check_input, print_cli_error, print_error, shown};
use super::timings;

/// Compile-time runs listed by `-profile_runs`.
const RUN_COST_ROWS: usize = 25;

/// Steps (loop back-edges, calls and `switch` jumps) one top-level compile-time run may take unless `-run_budget` says otherwise:
/// ten times what the editor allows, since a build may legitimately spend longer than a keystroke.
const DEFAULT_RUN_BUDGET: u64 = 10 * jaic::ide::lint_compile::CheckLimits::DEFAULT_EVAL_STEPS;

/// The same for a session under `-debug_compile_time`.
const DEBUG_RUN_BUDGET: u64 = 100 * DEFAULT_RUN_BUDGET;

pub(super) fn run(cli: Cli) -> ExitCode {
    jaic::knobs::set(tuning::knobs(&cli));

    if cli.timings_raw || cli.tuning.alloc_stats {
        timings::enable();
    }

    if cli.tuning.alloc_stats {
        jaic::alloc_profile::enable();
    }

    let debugger = match start_debugger(&cli) {
        Ok(session) => session,
        Err(code) => return code,
    };

    start_progress(&cli);

    let code = match &debugger {
        // Nothing runs until the client has said it is ready; one that left first ends the compile.
        Some(session) if !session.hub().wait_configured() => {
            print_error("the debugger client left before the compile started");
            ExitCode::from(1)
        }
        _ => timings::time("total", || compile_and_run(cli)),
    };

    // A failed compile ends with the failed verdict; a finished one already printed its own.
    jaic::progress::abandon();
    timings::report();

    // Interpreters flush their `-profile` counts when dropped, which has happened by now.
    if let Some(report) = jaic::interp::profile::report(40) {
        eprint!("{report}");
    }

    if let Some(report) = jaic::interp::profile::run_report(RUN_COST_ROWS) {
        eprint!("{report}");
    }

    jaic::interp::line_cover::write();

    if let Some(session) = debugger {
        // `ExitCode` hides its value, so the client is told whether the compile succeeded.
        session.finish(i32::from(code != ExitCode::SUCCESS));
    }

    code
}

/// Start the debugger `-debug_compile_time` asked for, if it did.
fn start_debugger(cli: &Cli) -> Result<Option<jaic_debug::Session>, ExitCode> {
    let Some(value) = &cli.tuning.debug_compile_time else {
        return Ok(None);
    };

    // A stored unit is declared from its record, so its `#run` would never run to be stopped in.
    if cli.tuning.unit_store.is_some() {
        print_error(
            "`-debug_compile_time` and `-dev_unit_store` cannot be used together: a unit read \
             from the store does not run its compile-time code",
        );

        return Err(ExitCode::from(2));
    }

    let started = jaic_debug::parse_mode(value)
        .map_err(|message| std::io::Error::new(std::io::ErrorKind::InvalidInput, message))
        .and_then(|mode| {
            let hub = jaic::debugger::Hub::new();

            jaic::debugger::install(Arc::clone(&hub));
            jaic_debug::start(mode, hub)
        });

    match started {
        Ok(session) => Ok(Some(session)),
        Err(error) => {
            print_error(&error.to_string());
            Err(ExitCode::from(2))
        }
    }
}

fn compile_and_run(mut cli: Cli) -> ExitCode {
    let stdlib = jaic::default_stdlib_dir();

    if let Some(message) = jaic::missing_stdlib(&stdlib) {
        print_error(&message);
        return ExitCode::from(1);
    }

    jaic::set_display_stdlib(&stdlib);
    jaic::interp::set_library_dirs(native_lib_dirs(&stdlib));

    if let Err(error) = check_input(&cli.file) {
        // An input that cannot be read is a failure of the command (1), not a mistake in
        // its arguments (2); see crates/jaic-syntax/src/diagnostics.rs.
        print_cli_error(error);
        return ExitCode::from(1);
    }

    let (path, main_dir) = match enter_main_directory(&mut cli) {
        Ok(located) => located,
        Err(code) => return code,
    };

    cli.settle_paths();
    let options = match compiler_options(&cli, &stdlib, &path) {
        Ok(options) => options,
        Err(code) => return code,
    };
    let fs: SharedFs = Arc::new(NativeFs);

    // Files of these folders show from the folder, wherever they are.
    jaic::set_display_modules(&options.import_paths);

    if cli.tuning.unit_store_loaded {
        let Some(store) = cli.tuning.unit_store.as_deref() else {
            print_error("`-dev_unit_store_loaded` needs `-dev_unit_store`");
            return ExitCode::from(2);
        };

        return store_loaded_units(options, fs, &path, store);
    }

    if cli.tuning.unit_records {
        return print_unit_records(options, fs, &path, cli.tuning.unit_store.as_deref());
    }

    let mut options = options;

    options.unit_store.clone_from(&cli.tuning.unit_store);

    let library = options.stdlib_root().unwrap_or(&stdlib).to_path_buf();
    // Unlike `-dev_unit_store`, a debugger session is fine: it makes everything as a compile with
    // no cache does (`Compiler::library_epoch`).
    let kept = cli
        .tuning
        .cache
        .as_deref()
        .and_then(|root| open_cache(&mut options, root, &library));

    if cli.no_check_bindings {
        disable_check_bindings(&mut cli, &options, &library);
    }

    // `OS == .WASM` code is written for the interpreter's sandbox host (virtual clock and files,
    // cooperative threads), so compile-time code of a wasm target runs there whatever the
    // command. `jaic -interp -os wasm` runs the program there too, the way the browser does, with
    // its output printed when the run ends; a build for wasm compiles it to a wasm module.
    let cwd = std::env::current_dir().unwrap_or_default();
    let shared_sandbox = Shared::new(SandboxHost::with_files(fs.clone(), &cwd.to_string_lossy()));

    // A target whose pointers are narrower than the compiler's cannot call the compiler's own C
    // functions either: its pointers are offsets into the interpreter's address window, so its
    // compile-time code runs on the sandbox host too.
    shared_sandbox.borrow_mut().set_cpu(options.cpu);
    let narrow = options.layout.is_foreign_memory();

    // Only the memory is emulated: compile-time code of such a native target reads the
    // variables the compiler was started with, as it does in a build for the host. A wasm
    // target keeps the sandbox's empty environment.
    shared_sandbox.borrow_mut().real_environment = narrow && options.os != TargetOs::Wasm;
    // Programs it starts are started for real too, as a native build's compile-time code does.
    shared_sandbox.borrow_mut().run_processes = narrow && options.os != TargetOs::Wasm;

    let sandbox = (options.os == TargetOs::Wasm || narrow).then(|| shared_sandbox.clone());

    if cli.mode == Mode::Interp
        && sandbox.is_some()
        && let Some(listen) = jacket_config::env::TCP_LISTEN.non_empty()
    {
        let addresses: Vec<String> = listen
            .to_string_lossy()
            .split(',')
            .map(|address| address.trim().to_string())
            .filter(|address| !address.is_empty())
            .collect();

        if let Err(message) = shared_sandbox.borrow_mut().preopen_listeners(&addresses) {
            print_error(&message);
            return ExitCode::from(1);
        }
    }

    let workspaces = create_workspaces(&cli, &options, &fs, &shared_sandbox);
    // With `+Plugin` the top-level program is the plugins' metaprogram: it runs on the host, and
    // the target is the program's, which the workspace it creates starts from.
    let top_level = if cli.plugins.is_empty() {
        options
    } else {
        host_options(&cli, &stdlib, &path)
    };
    let top_level_sandbox = cli.plugins.is_empty().then_some(sandbox.as_ref()).flatten();
    // jaic exits right after: tearing down the syntax trees and the program takes about a tenth
    // of a large check, and nothing observes it. After `-interp` the program's threads are left
    // to the exit too, as a native program's are; joining one blocked in C would never return.
    let mut compiler = LeakOnExit::new(Compiler::new(top_level, fs), |c| {
        c.ct.interp.stop_for_exit();
    });

    if let Some(host) = top_level_sandbox {
        compiler
            .ct
            .interp
            .set_host(Box::new(SharedHost(host.clone())));
    }

    let emit_references = cli
        .emit_references
        .as_ref()
        .filter(|_| cli.mode == Mode::Check);

    if emit_references.is_some() {
        compiler.ed.record(jaic::ide::IdeFacts::outside(
            jaic::canonicalize(&library).unwrap_or_else(|_| library.clone()),
        ));
    }

    if cli.deps || cli.deps_file.is_some() {
        Workspaces::record_source_files(&workspaces);
    }

    compiler.attach_workspaces(&workspaces);
    // `-os wasm` / `-target wasm64-unknown-wasi`: a WASI command, with its runtime added.
    let wasi = cli.mode == Mode::Build
        && jaic::build::wants_wasi_runtime(cli.build_target().ok().flatten());

    if cli.verbose {
        announce(&cli, &path);
    }

    if !compile_front_end(
        &mut compiler,
        &cli,
        &path,
        wasi,
        &shared_sandbox,
        &workspaces,
    ) {
        return ExitCode::from(1);
    }

    let finished = timings::time("workspaces", || {
        jaic::build::finish_all(&workspaces, &mut compiler.ct.interp.step_budget)
    });

    if matches!(cli.mode, Mode::Build | Mode::Check) {
        flush_sandbox(&shared_sandbox);
    }

    if let Err(message) = finished {
        print_error(&message);
        return ExitCode::from(1);
    }

    if workspaces.borrow().any_failed() {
        return ExitCode::from(1);
    }

    if cli.verbose {
        let created = workspaces.borrow().created_workspaces();

        if created > 0 {
            eprintln!("jaic: the metaprogram built {created} workspace(s)");
        }
    }

    let settings = workspaces.borrow().top_level_settings();

    // The prelude gave the top-level program the settings, so its own output always has them.
    let top_level_writes = settings.do_output && settings.output_type != OutputType::NoOutput;

    if cli.mode == Mode::Build
        && !top_level_writes
        && !report_unapplied_profile(&compiler, &cli, &workspaces)
    {
        return ExitCode::from(1);
    }

    if let Err(diagnostic) = compiler.finalize_runtime_configuration() {
        jaic::progress::report_error(&compiler.render(&diagnostic));
        return ExitCode::from(1);
    }

    if let Some(cache) = &kept {
        if cli.verbose {
            eprintln!(
                "jaic: cache: {:?}",
                jaic::sema::unit_cache::UnitUses::total()
            );
        }

        timings::time("cache", || {
            // The first build of a program keeps its bodies and functions and nothing else, so it
            // costs little more than a build with no cache; a build that found something kept
            // adds the library's units, a share of them each time.
            // Bodies are lowered by the compiler of the program's workspace, which this one is
            // not always, so the hits of every compiler of the process count.
            if jaic::sema::unit_cache::UnitUses::total().body_hit > 0 {
                compiler.fill_unit_cache_as_resolved(CACHE_FILL_SHARE);
            }

            cache.flush_disk(&compiler.library_files());
        });
    }

    for file in [&cli.deps_file, &cli.emit_references].into_iter().flatten() {
        if let Err(message) = jaic::build::check_not_a_source(&compiler, file) {
            print_error(&message);
            return ExitCode::from(1);
        }
    }

    if let Some(file) = &cli.deps_file
        && let Err(error) = write_deps_file(file, &compiler, &workspaces.borrow())
    {
        print_error(&format!("cannot write `{}`: {error}", file.display()));
        return ExitCode::from(1);
    }

    if let Some(file) = emit_references {
        let library = jaic::canonicalize(&library).unwrap_or(library);
        let lines = jaic::ide::references_json_lines(&compiler.ide_stdlib_references(&library));

        if let Err(error) = jacket_config::fs::write_atomic(file, &lines) {
            print_error(&format!("cannot write `{}`: {error}", file.display()));
            return ExitCode::from(1);
        }
    }

    if cli.cache_stats {
        for unit in compiler.cache_report() {
            for line in unit.lines() {
                println!("{line}");
            }

            if let Some(line) = unit.options_line() {
                println!("{line}");
            }
        }

        // What keeping the units a process declared would come to.
        let cache = std::sync::Arc::new(jaic::sema::unit_cache::UnitCache::default());

        compiler.options.unit_cache = Some(cache.clone());
        compiler.fill_unit_cache(&[]);

        let stats = cache.stats();

        println!(
            "unit cache: {} units kept, {} rerun, {} bytes",
            stats.built, stats.refused, stats.bytes
        );
    }

    match cli.mode {
        Mode::Check => {
            jaic::progress::finish("checked", "", "");

            if cli.deps {
                print_deps(&compiler, &workspaces.borrow());
            }

            ExitCode::SUCCESS
        }
        Mode::Interp => {
            jaic::progress::finish("compiled", "", "");
            jaic::progress::after("running", &shown(&path));

            if cli.plugins.is_empty() {
                // The written code's checks, as the build's settings left them; compile-time
                // code kept them all.
                jaic::build::profile::turn_off_checks(&mut compiler, &settings);
                interpret(&mut compiler, &cli, &path, &main_dir, sandbox.as_ref())
            } else if let Some(program) = Workspaces::take_program_to_run(&workspaces) {
                let mut program = LeakOnExit::new(*program, |c| c.ct.interp.stop_for_exit());
                interpret(&mut program, &cli, &path, &main_dir, sandbox.as_ref())
            } else {
                // The plugins asked for no output: there is no program to run.
                ExitCode::SUCCESS
            }
        }
        Mode::Build => {
            // The status line names the build's level, which the command line's flags already
            // set.
            let optimized = cli.build_settings.opt_level.0 > 0;

            jaic::progress::set_optimized(optimized);
            let created = workspaces.borrow().created_workspaces();
            let code = write_program(&mut compiler, &cli, &path, settings, created);

            if code == ExitCode::SUCCESS {
                // The output that was written says what the build was: a metaprogram's
                // workspace sets its own options.
                let optimized = jaic::progress::written_optimized().unwrap_or(optimized);

                if optimized {
                    jaic::progress::finish("built", "optimized", "");
                } else {
                    jaic::progress::finish("built", "debug", "[unoptimized]");
                }
            }

            code
        }
    }
}

/// The `unapplied-build-profile` warning, once every workspace has written its output: the
/// build has a profile and no output came from a workspace that received it. Returns false when
/// `-D` made the warning an error.
fn report_unapplied_profile(
    compiler: &Compiler,
    cli: &Cli,
    workspaces: &jaic::build::SharedWorkspaces,
) -> bool {
    let Some(warning) = workspaces.borrow().unapplied_build_profile() else {
        return true;
    };
    let Some(warning) = cli.levels.apply(warning) else {
        return true;
    };
    let denied = warning.severity == jaic::diagnostics::Severity::Error;

    if !cli.quiet || denied {
        jaic::progress::report_warning(&compiler.render(&warning));
    }

    !denied
}

/// The build status (`jaic::progress`): the header now, rows as each phase finishes, a live line
/// on a terminal as the compile runs, and the verdict at the end. The name is the main
/// file's, or the project's when jacket passes one in `JACKET_PROJECT`.
fn start_progress(cli: &Cli) {
    jaic::progress::set_verbose(cli.verbose);
    let mode = jaic::progress::mode(cli.quiet, cli.colorless() || cli.msvc_format);

    if mode == jaic::progress::Mode::Off {
        return;
    }

    let path = Path::new(&cli.file);
    let name = jacket_config::env::PROJECT
        .get()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| {
            path.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        });
    let target = cli.build_target().ok().flatten().map_or_else(
        || jaic::target::Target::host().to_string(),
        |t| t.to_string(),
    );
    let version = format!("jaic {}", env!("CARGO_PKG_VERSION"));
    let dot = jaic::progress::Look::stderr(false).glyph(jaic::progress::view::Glyph::Dot);

    jaic::progress::start(mode, &name, &format!("{target} {dot} {version}"));

    // jacket passes the entry file as an absolute path; show paths as the user would type them.
    if path.is_absolute() {
        jaic::set_display_base(std::env::current_dir().unwrap_or_default());
    }

    if let Some(text) = unusual_toolchain() {
        jaic::progress::note("toolchain", &text);
    }
}

/// What makes this jaic differ from the one installed: a custom stdlib, a development build, or
/// a toolchain jacket pinned or overrode (`JACKET_TOOLCHAIN`). `None` for the usual case, where
/// the header's version says it all.
fn unusual_toolchain() -> Option<String> {
    let mut parts = Vec::new();

    if let Some(note) = jacket_config::env::TOOLCHAIN
        .get()
        .filter(|n| !n.is_empty())
    {
        parts.push(note);
    }

    let source = jaic::paths::stdlib_source();

    parts.extend(stdlib_note(source));

    if development_build(cfg!(debug_assertions), source) {
        parts.push("development build".to_string());
    }

    (!parts.is_empty()).then(|| parts.join(", "))
}

/// Whether the toolchain row says `development build`: a debug build, unless it runs from an
/// installation's layout (`jacket doc` runs its captures that way).
fn development_build(debug: bool, source: jaic::paths::StdlibSource) -> bool {
    debug && source != jaic::paths::StdlibSource::Executable
}

/// What the toolchain row says of where the standard library comes from: nothing for the
/// installed one beside the executable.
///
/// ```text
/// stdlib_note(StdlibSource::Checkout) == Some("stdlib from checkout")
/// ```
fn stdlib_note(source: jaic::paths::StdlibSource) -> Option<String> {
    use jaic::paths::StdlibSource;

    match source {
        StdlibSource::Variable => Some("custom stdlib (JAIC_STDLIB)".to_string()),
        StdlibSource::Checkout => Some("stdlib from checkout".to_string()),
        StdlibSource::Executable => None,
    }
}

/// Resolve the main file and move into its directory. Like `jai`, the program runs from the
/// main file's directory (so its meaning does not depend on where the compiler was started);
/// paths given on the command line stay relative to the original directory, so they are made
/// absolute first. Returns the main file and its directory.
fn enter_main_directory(cli: &mut Cli) -> Result<(PathBuf, PathBuf), ExitCode> {
    // Absolute even where the file's real path cannot be resolved (Windows inside an
    // `AppContainer`): the directory changes below, and a relative name would then miss.
    let file = Path::new(&cli.file);
    let path = jaic::paths::real_or_absolute(file, jaic::canonicalize(file))
        .unwrap_or_else(|| file.to_path_buf());
    let absolute = |p: &PathBuf| std::path::absolute(p).unwrap_or_else(|_| p.clone());

    cli.shared.imports = cli.shared.imports.iter().map(absolute).collect();
    cli.shared.package_imports = cli
        .shared
        .package_imports
        .iter()
        .map(|(package, dir)| (absolute(package), absolute(dir)))
        .collect();

    for (_, dir) in &mut cli.shared.binding_dirs {
        *dir = absolute(dir);
    }

    cli.output_path = cli.output_path.as_ref().map(absolute);
    cli.intermediate_path = cli.intermediate_path.as_ref().map(absolute);
    cli.sysroot = cli.sysroot.as_ref().map(absolute);
    cli.compiler_rt = cli.compiler_rt.as_ref().map(absolute);

    // `-exe` with a directory is taken from where jaic was started, like the paths above, and
    // splits into the output path and the executable's name; a bare name goes into the
    // directory jaic was started in (or into `-output_path`).
    if let Some(exe) = cli.exe.clone()
        && cli.output_path.is_none()
    {
        let full = absolute(&PathBuf::from(&exe));

        if let (Some(dir), Some(name)) = (full.parent(), full.file_name()) {
            cli.output_path = Some(dir.to_path_buf());
            cli.exe = Some(name.to_string_lossy().into_owned());
        }
    }

    cli.emit_ir = cli.emit_ir.as_ref().map(absolute);
    let main_dir = path.parent().map_or_default(PathBuf::from);
    let started_in = std::env::current_dir().unwrap_or_default();

    if cli.mode == Mode::Interp {
        jaic::set_interpreted_working_directory(&started_in);
    }

    jaic::set_display_base(started_in);

    if !main_dir.as_os_str().is_empty() && std::env::set_current_dir(&main_dir).is_err() {
        eprintln!("error: cannot change directory to {}", main_dir.display());
        return Err(ExitCode::from(1));
    }

    Ok((path, main_dir))
}

/// The compiler options the command line asks for: checks, target and where imports are found.
pub(super) fn compiler_options(cli: &Cli, stdlib: &Path, main: &Path) -> Result<Options, ExitCode> {
    let mut options = host_options(cli, stdlib, main);

    match cli.build_target() {
        Ok(Some(target)) => target.apply(&mut options),
        // `-os`/`-cpu` for checking only.
        Ok(None) => jaic::target::select_os_cpu(&mut options, cli.shared.os, cli.shared.cpu),
        Err(message) => {
            print_error(&message);
            return Err(ExitCode::from(2));
        }
    }

    Ok(options)
}

/// The builds `jacket dep sync` recorded for `main`: in its project, else beside it.
fn recorded_bindings(
    main: &Path,
    project: Option<&jacket_config::Location>,
) -> jacket_config::bindings::Roots {
    let files = jacket_config::Disk;
    let main = jaic::canonicalize(main).unwrap_or_else(|_| main.to_path_buf());
    let Some(project) = project else {
        let beside = main.parent().unwrap_or(&main);

        return jacket_config::bindings::roots(&files, beside, &BTreeMap::new());
    };
    // A settings file that does not read is jacket's to report.
    let Ok(loaded) = jacket_config::load_at(&files, project.clone()) else {
        return jacket_config::bindings::Roots::default();
    };
    let root = loaded.workspace_root.as_deref().unwrap_or(&project.dir);
    let mut entries = loaded.config.dependencies.clone();

    entries.extend(loaded.config.workspace.dependencies.clone());
    jacket_config::bindings::roots(&files, root, &entries)
}

/// `path` as a shell takes it.
fn shell_word(path: &Path) -> String {
    let text = path.display().to_string();

    if text.contains(' ') {
        format!("\"{text}\"")
    } else {
        text
    }
}

/// [`compiler_options`] for the machine jaic runs on, whatever the target.
fn host_options(cli: &Cli, stdlib: &Path, main: &Path) -> Options {
    let mut inputs = jaic::project::ProgramInputs::for_file(&NativeFs, main, stdlib);

    cli.shared.add_roots(&mut inputs);

    // Run directly, jaic reads what `jacket dep sync` built; jacket passes it on the command line.
    let project = jacket_config::locate(
        &jacket_config::Disk,
        &jaic::canonicalize(main).unwrap_or_else(|_| main.to_path_buf()),
    );

    if inputs.bindings.built.is_empty() && inputs.bindings.pinned.is_empty() {
        inputs.bindings = recorded_bindings(main, project.as_ref());
    }

    if Driver::current() == Driver::Jaic || project.is_none() {
        inputs.bindings.sync_file = Some(shell_word(main));
    }

    let mut options = Options::for_program(&NativeFs, main, &inputs);

    if cli.no_dce {
        options.dead_code = DeadCode::None;
    }

    options.module_entry = cli.module_entry;
    options.check_unused_in = cli
        .check_unused_in
        .as_ref()
        .map(|dir| jaic::canonicalize(dir).unwrap_or_else(|_| dir.clone()));

    // A `#run` that never ends must not hang a build: 0 asks for no limit.
    options.eval_step_limit = match cli.tuning.run_budget {
        Some(0) => None,
        Some(blocks) => Some(blocks),
        // A debugger is slow and a stop is not work: a runaway loop still ends, much later.
        None if cli.tuning.debug_compile_time.is_some() => Some(DEBUG_RUN_BUDGET),
        None => Some(DEFAULT_RUN_BUDGET),
    };
    options.eval_step_flag = Some("-run_budget");
    // Native output and a compile-time debugger have a use for variable and type descriptions.
    options.debug_info = cli.mode == Mode::Build || cli.tuning.debug_compile_time.is_some();

    options.names_without_positions = cli.tuning.module_units;

    if cli.backtrace_on_crash && options.os != TargetOs::Wasm {
        options.backtrace_on_crash = true;
    }

    if cli.no_backtrace_on_crash {
        options.backtrace_on_crash = false;
    }

    options
}

/// The registry of workspaces a metaprogram creates.
fn create_workspaces(
    cli: &Cli,
    options: &Options,
    fs: &SharedFs,
    shared_sandbox: &Shared<SandboxHost>,
) -> jaic::build::SharedWorkspaces {
    // What workspaces created by metaprograms ask for is written by a build and `-interp` alike:
    // `-interp` differs only in interpreting the top-level program instead of compiling it.
    // `-check` only checks.
    let writes_workspaces = match cli.mode {
        Mode::Build => true,
        Mode::Interp => !cli.no_workspace_output,
        Mode::Check => false,
    };
    let backend: Option<Box<dyn OutputBackend>> = writes_workspaces.then(|| {
        Box::new(native_backend(cli, options.unit_cache.clone())) as Box<dyn OutputBackend>
    });
    let workspace_sandbox = shared_sandbox.clone();
    let quiet = cli.quiet;
    let workspaces = Workspaces::new(BuildEnv {
        fs: fs.clone(),
        options: options.clone(),
        backend,
        // Under `jacket check` nobody expects output: the command says it only checks.
        unwritten_output_hint: (cli.mode == Mode::Check
            && !cli.quiet
            && jacket_config::driver::Driver::current() == jacket_config::driver::Driver::Jaic)
            .then(|| jaic::build::UnwrittenOutputHint {
                main_file: cli.file.clone(),
            }),
        command_line: cli.command_line.clone(),
        make_host: Box::new(move |os, narrow| {
            if os == TargetOs::Wasm || narrow {
                Box::new(SharedHost(workspace_sandbox.clone()))
            } else {
                Box::new(NativeHost)
            }
        }),
        report: Box::new(move |severity, text| {
            if quiet && severity.is_chatter() {
                return;
            }

            // Counted on the verdict and printed after it, as the main program's are.
            match severity {
                jaic::build::ReportSeverity::Error => jaic::progress::report_error(text),
                jaic::build::ReportSeverity::Warning => jaic::progress::report_warning(text),
                jaic::build::ReportSeverity::Info => jaic::progress::report(text),
            }
        }),
        observer: Some(Box::new(FreeWhenNeeded::default())),
    });
    let requested = requested_settings(cli, options);

    Workspaces::set_build_settings(&workspaces, Some(cli.build_settings.clone()));

    if !cli.plugins.is_empty() {
        // The plugins compile the program in the first workspace they create.
        Workspaces::start_first_created_from(&workspaces, requested.clone());
    }

    Workspaces::start_from(&workspaces, requested);
    Workspaces::start_created_for(&workspaces, explicit_target(cli));

    if cli.mode == Mode::Interp && !cli.plugins.is_empty() {
        // The program the plugins compile is interpreted, not written: it is the first
        // workspace the plugin metaprogram creates.
        Workspaces::run_instead_of_writing(&workspaces, Workspaces::FIRST_CREATED_WORKSPACE);
    }

    workspaces
}

/// The target the command line names (`-target`, `-os`, `-cpu`), which each workspace the build's
/// metaprogram creates builds for; `None` for the host.
fn explicit_target(cli: &Cli) -> Option<jaic::target::Target> {
    (cli.shared.target.is_some() || cli.shared.os.is_some() || cli.shared.cpu.is_some())
        .then(|| cli.build_target().ok().flatten())
        .flatten()
}

/// The build options the command line asks for beyond the build's settings, which the top-level
/// program and the program it compiles start from: the output and object folders (`-exe`,
/// `-output_path`, `-intermediate_path`) and the crash handler and dead code switches. The
/// optimization level, checks and debug information are the build's settings, which
/// `apply_build_profile` gives the program.
fn requested_settings(cli: &Cli, options: &Options) -> BuildSettings {
    let mut settings = BuildSettings::default();

    for (slot, path) in [
        (&mut settings.output_path, &cli.output_path),
        (&mut settings.intermediate_path, &cli.intermediate_path),
    ] {
        if let Some(path) = path {
            *slot = path.to_string_lossy().into_owned();
        }
    }

    if cli.shared_library {
        settings.output_type = OutputType::DynamicLibrary;
    }

    if cli.backtrace_on_crash {
        settings.backtrace_on_crash = Some(true);
    }

    if cli.no_backtrace_on_crash {
        settings.backtrace_on_crash = Some(false);
    }

    if options.dead_code == DeadCode::None {
        settings.dead_code_elimination = Some(DeadCode::None);
    }

    settings
}

/// `-no_check_bindings`: sets `CHECK_BINDINGS=false` on the plugins that resolve, on the import
/// path, to the standard library's `Check` module (not on any module that merely has the name).
pub(super) fn disable_check_bindings(cli: &mut Cli, options: &jaic::sema::Options, stdlib: &Path) {
    let check = jaic::canonicalize(jaic::paths::module_entry(&stdlib.join("Check"))).ok();

    for plugin in &mut cli.plugins {
        let entry = jaic::sema::find_module_in(
            &NativeFs,
            &options.import_paths,
            &options.package_imports,
            &plugin.module,
            Path::new(""),
        )
        .and_then(|entry| jaic::canonicalize(&entry).ok());

        if entry.is_some() && entry == check {
            plugin.default_parameter("CHECK_BINDINGS", "false");
        }
    }
}

/// The source files the compile read (the prelude, `#import`s and `#load`s included), absolute,
/// sorted and unique. Virtual sources have no file.
fn read_files(compiler: &Compiler, workspaces: &Workspaces) -> Vec<String> {
    let mut files: Vec<String> = compiler
        .src
        .sources
        .files()
        .map(Path::to_path_buf)
        .chain(workspaces.source_files())
        .map(|path| {
            let path = std::path::absolute(&path).unwrap_or(path);
            path.display().to_string()
        })
        .collect();

    files.sort();
    files.dedup();
    files
}

/// `-deps`: the files the compile read, one per line after a line break (compile-time code may
/// have printed text that does not end in one).
fn print_deps(compiler: &Compiler, workspaces: &Workspaces) {
    let mut out = String::from("\n");

    for file in read_files(compiler, workspaces) {
        out.push_str(&file);
        out.push('\n');
    }

    jaic::stdout::write_or_exit(&out, 1);
}

/// `-deps_file`: the same list as `-deps`, one file per line, written to `path` through a
/// temporary file and a rename, so a reader never sees half a list.
fn write_deps_file(
    path: &Path,
    compiler: &Compiler,
    workspaces: &Workspaces,
) -> std::io::Result<()> {
    let mut out = String::new();

    for file in read_files(compiler, workspaces) {
        out.push_str(&file);
        out.push('\n');
    }

    jacket_config::fs::write_atomic(path, &out)
}

/// `-verbose`: what is about to be done.
fn announce(cli: &Cli, path: &Path) {
    let what = match cli.mode {
        Mode::Build => "building",
        Mode::Check => "checking",
        Mode::Interp => "interpreting",
    };

    eprintln!("jaic: {what} {}", shown(path));

    if !cli.plugins.is_empty() {
        let names: Vec<&str> = cli.plugins.iter().map(|p| p.module.as_str()).collect();

        eprintln!("jaic: plugins: {}", names.join(", "));
    }
}

/// Parse and check the program (or the plugin metaprogram that compiles it), printing warnings
/// and the error that stops it. Returns whether it compiled.
fn compile_front_end(
    compiler: &mut Compiler,
    cli: &Cli,
    path: &Path,
    wasi: bool,
    shared_sandbox: &Shared<SandboxHost>,
    workspaces: &jaic::build::SharedWorkspaces,
) -> bool {
    // The rules a flag allows stay off for the compile. A rule no flag names takes its level
    // from `jacket.toml`, which is read before the compile only when such a rule could be
    // allowed there, so a rule the file allows does none of its work either.
    let flagged = jaic::meaning::LintSet::from_levels(&cli.levels);
    let settled: Option<jaic::diagnostics::Levels> = if flagged
        .rules()
        .iter()
        .any(|i| !cli.levels.set_by_name(i.name))
    {
        match project_lint_levels(path) {
            Ok(settings) => settings.map(|s| cli.levels.clone().with_settings(s)),
            Err(e) => {
                super::parse::print_cli_error(e);
                return false;
            }
        }
    } else {
        None
    };
    let levels = settled.as_ref().unwrap_or(&cli.levels);
    let set = jaic::meaning::LintSet::from_levels(levels);

    jaic::meaning::enable(compiler, &set);

    let compiled = if cli.plugins.is_empty() {
        // The settings prelude first, so the build's settings are in place before the program's
        // own compile-time code changes them. The workspace starts with the default settings and
        // the command line's folders, so a build that keeps the defaults needs no prelude and
        // does not compile `Compiler` for it.
        let mut sources: Vec<ProgramSource> = cli
            .build_settings
            .changes_settings()
            .then(|| ProgramSource::Generated(jaic::build::SETTINGS_PRELUDE.into()))
            .into_iter()
            .collect();

        sources.push(ProgramSource::File(path.to_path_buf()));

        sources.extend(cli.added_sources().into_iter().map(ProgramSource::String));

        if wasi
            && let Some(import) =
                jaic::build::wasi_runtime_import(cli.build_target().ok().flatten())
        {
            sources.push(ProgramSource::Generated(import.into()));
        }

        timings::time("front end", || {
            let compiled = compiler.compile_sources(&sources);

            timings::set_script(path);
            timings::set_workspaces(workspaces.borrow().created_workspaces());
            compiled
        })
    } else {
        let source = cli.plugin_metaprogram(path, wasi);

        timings::time("front end", || {
            let compiled = compiler.compile_sources(&[ProgramSource::Generated(source)]);

            timings::set_script(path);
            timings::set_workspaces(workspaces.borrow().created_workspaces());
            compiled
        })
    };

    if matches!(cli.mode, Mode::Build | Mode::Check) {
        // What compile-time code printed when it runs in the sandbox (a 32-bit or wasm target).
        flush_sandbox(shared_sandbox);
    }

    // The warnings as `-A`, `-W`, `-D` and `[lint]` and the `// jailint: allow(...)` comments leave
    // them. A warning a level allows is dropped before its file is read for comments.
    let mut silencer = jaic::suppress::Silencer::default();
    let state = jaic::meaning::State::default();
    let mut found = jaic::meaning::check(
        compiler,
        &set,
        levels,
        &state,
        &mut silencer,
        compiled.is_ok(),
    );

    // After every rule has been through the comments: what no finding used is stale. The
    // compiler's warnings are never judged, so they need not have been through them.
    found.extend(jaic::meaning::judge_suppressions(
        compiler, levels, &state, &silencer,
    ));
    // A warning no flag names takes its level from the file, which is read here if it was not
    // before the compile.
    let settled_late;
    let levels = if settled.is_none()
        && compiler
            .diag
            .warnings
            .iter()
            .any(|w| !cli.levels.set_by_flag(w.code))
    {
        match project_lint_levels(path) {
            Ok(Some(settings)) => {
                settled_late = cli.levels.clone().with_settings(settings);
                &settled_late
            }
            Ok(None) => &cli.levels,
            Err(e) => {
                super::parse::print_cli_error(e);
                return false;
            }
        }
    } else {
        levels
    };
    let warnings: Vec<_> = compiler
        .diag
        .warnings
        .iter()
        .filter_map(|w| {
            let path = levels
                .has_overrides()
                .then(|| {
                    let source = compiler.src.sources.try_get(w.span.file)?;

                    Some(compiler.src.fs.canonical(Path::new(source.path.as_file()?)))
                })
                .flatten();
            let leveled = levels.apply_at(w.clone(), path.as_deref())?;

            // A comment silences a warning whatever level it has, so a denied one too.
            (!silencer.silences(compiler, w)).then_some(leveled)
        })
        .collect();

    found.sort_by(|(_, a), (_, b)| (&a.path, a.start).cmp(&(&b.path, b.start)));
    let denied = warnings
        .iter()
        .any(|w| w.severity == jaic::diagnostics::Severity::Error)
        || found
            .iter()
            .any(|(_, l)| l.level == jaic::diagnostics::Level::Deny);

    if !cli.quiet || denied {
        let mut texts: Vec<String> = Vec::with_capacity(warnings.len() + found.len());

        for warning in &warnings {
            if !cli.quiet || warning.severity == jaic::diagnostics::Severity::Error {
                texts.push(compiler.render(warning));
            }
        }

        for (file, lint) in &found {
            if !cli.quiet || lint.level == jaic::diagnostics::Level::Deny {
                texts.push(jaic::meaning::render_lint(compiler, *file, lint));
            }
        }

        // One write for all of them: a project with thousands of warnings makes a system call each otherwise.
        jaic::progress::report_warnings(&texts);
    }

    let failure = compiled.as_ref().err().map(|d| d.code);
    let shown = warnings.iter().map(|w| w.code).filter(|_| !cli.quiet);

    if let Err(d) = compiled {
        jaic::progress::report_error(&compiler.render(&d));
        explain_hint(failure.into_iter().chain(shown));

        return false;
    }

    explain_hint(shown);
    !denied
}

/// When stderr is a terminal, one line pointing at `jacket explain` for the first of `codes`
/// that has an explanation. It is left out of piped output so logs and golden files stay as
/// the diagnostics themselves.
fn explain_hint(codes: impl IntoIterator<Item = jaic::diagnostics::Code>) {
    use std::io::IsTerminal;

    if !std::io::stderr().is_terminal() {
        return;
    }

    if let Some(code) = codes.into_iter().find(|c| c.explanation().is_some()) {
        jaic::progress::report(&format!(
            "help: run `jacket explain {code}` for more about `{code}`"
        ));
    }
}

/// `-interp`: run the program in the interpreter and return its exit status.
fn interpret(
    compiler: &mut Compiler,
    cli: &Cli,
    path: &Path,
    main_dir: &Path,
    sandbox: Option<&Shared<SandboxHost>>,
) -> ExitCode {
    // The program sees itself as the executable a build would write next to its
    // main file (not `jaic`), so data found relative to the executable is found.
    if sandbox.is_none() {
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let name = if cfg!(windows) {
            format!("{stem}.exe")
        } else {
            stem.into_owned()
        };

        compiler.ct.interp.run_executable = Some(main_dir.join(name).display().to_string());
    }

    // `-run_budget` bounds compile-time runs. Left in place, the program would get what the last
    // of them left over, so how long it may run would depend on the compile-time code before it.
    compiler.ct.interp.end_compile_time_budget();
    let outcome = timings::time("run", || compiler.run_program_with_args(&cli.program_args));

    if let Some(host) = sandbox {
        use std::io::Write;
        let host = host.borrow();
        let _ = std::io::stdout().write_all(&host.stdout);
        let _ = std::io::stderr().write_all(&host.stderr);
    }

    match outcome {
        Ok(code) => ExitCode::from(code as u8),
        Err(d) => {
            eprintln!("{}", compiler.render(&d));
            ExitCode::from(1)
        }
    }
}

/// The error for a program with no usable `main`, or `None` when it has one or its output is
/// not an executable. `created` is how many workspaces the file's compile-time code made: a file
/// with no `main` that made one is a build file that forgot to turn its own output off.
fn missing_main(
    compiler: &Compiler,
    path: &Path,
    settings: &BuildSettings,
    created: usize,
) -> Option<ExitCode> {
    if settings.output_type != OutputType::Executable || !compiler.misses_main() {
        return None;
    }

    let file = shown(path);
    let help = if created > 0 {
        format!(
            "`{file}` built another workspace, so it is a build file: add \
             `set_build_options_dc(.{{do_output = false}});` to its `#run` so it writes no program of its own"
        )
    } else {
        format!(
            "add `main :: () {{ ... }}` as the program's starting point, or use `{}` to only check the code",
            jacket_config::driver::Driver::current().check(&file)
        )
    };

    print_error(&format!(
        "`{file}` has no `main` procedure, so there is no program to write\nhelp: {help}"
    ));
    Some(ExitCode::from(NO_MAIN_STATUS))
}

/// A build: write the top-level program unless the metaprogram turned its output off.
/// `created` is passed on to [`missing_main`].
fn write_program(
    compiler: &mut Compiler,
    cli: &Cli,
    path: &Path,
    settings: BuildSettings,
    created: usize,
) -> ExitCode {
    // A metaprogram that turned its own output off has nothing to write.
    if !settings.do_output || settings.output_type == OutputType::NoOutput {
        return ExitCode::SUCCESS;
    }

    if let Some(code) = missing_main(compiler, path, &settings, created) {
        return code;
    }

    jaic::build::profile::turn_off_checks(compiler, &settings);

    if settings.emit_debug_info == Some(false) {
        compiler.options.debug_info = false;
    }

    match build(compiler, cli, path, settings) {
        Ok(()) => ExitCode::SUCCESS,
        Err(BuildFailure::NoNativeBackend) => {
            print_error(NO_NATIVE_BACKEND);
            ExitCode::from(NO_NATIVE_BACKEND_STATUS)
        }
        Err(BuildFailure::Message(message)) => {
            print_error(&message);
            ExitCode::from(1)
        }
    }
}

/// `-dev_unit_store_loaded`: writes the records of each unit the program at `program` loads, with
/// the parameters it loads it with, into `store`. A unit that does not export is named and left out.
fn store_loaded_units(
    options: jaic::sema::Options,
    fs: SharedFs,
    program: &Path,
    store: &Path,
) -> ExitCode {
    use jaic::sema::unit_cache;

    let units = match unit_cache::loaded_units(options.clone(), fs.clone(), program) {
        Ok(units) => units,
        Err(error) => {
            print_error(&format!("cannot load `{}`: {error:?}", program.display()));
            return ExitCode::from(1);
        }
    };

    if let Err(error) = std::fs::create_dir_all(store) {
        print_error(&format!("cannot create `{}`: {error}", store.display()));
        return ExitCode::from(1);
    }

    for (entry, params) in units {
        match unit_cache::export_unit_with(options.clone(), fs.clone(), &entry, params) {
            Ok(records) => {
                let file = unit_cache::store_file(store, &records.unit.path, &records.unit.params);

                if let Err(error) = std::fs::write(&file, unit_cache::codec::encode(&records)) {
                    print_error(&format!("cannot write `{}`: {error}", file.display()));
                    return ExitCode::from(1);
                }
            }
            Err(error) => println!("not stored: {}: {error:?}", entry.display()),
        }
    }

    ExitCode::SUCCESS
}

/// `-dev_unit_records`: the records of the unit whose entry file is `entry`, as the module cache
/// would write them. The text is the same under every `JAIC_*_SCRAMBLE` seed.
fn print_unit_records(
    options: jaic::sema::Options,
    fs: SharedFs,
    entry: &Path,
    store: Option<&Path>,
) -> ExitCode {
    // `Runtime_Support` is the one unit the compiler loads with parameters.
    let params = if entry
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|n| n == "Runtime_Support")
    {
        jaic::sema::unit_cache::runtime_support_params(&options)
    } else {
        Vec::new()
    };

    match jaic::sema::unit_cache::export_unit_with(options, fs, entry, params) {
        Ok(records) => {
            let Some(store) = store else {
                println!("{records:#?}");
                return ExitCode::SUCCESS;
            };
            let file =
                jaic::sema::unit_cache::store_file(store, &records.unit.path, &records.unit.params);
            let bytes = jaic::sema::unit_cache::codec::encode(&records);

            match std::fs::create_dir_all(store).and_then(|()| std::fs::write(&file, bytes)) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    print_error(&format!("cannot write `{}`: {error}", file.display()));
                    ExitCode::from(1)
                }
            }
        }
        Err(error) => {
            // The lines `-cache_stats` prints for a unit the cache would rerun.
            if let Some(reasons) = error.reasons() {
                for line in reasons {
                    println!("{line}");
                }
            }

            print_error(&format!("no records for `{}`: {error:?}", entry.display()));
            ExitCode::from(1)
        }
    }
}

/// The `[lint]` levels of the `jacket.toml` nearest the program's main file, if there is one, so
/// `jaic`, `jacket build` and the language server agree on which warnings are shown. Read only
/// when a warning has a level the flags did not decide, so a compile with nothing to say, or
/// with every rule allowed on the command line, never looks for the file.
fn project_lint_levels(
    path: &Path,
) -> Result<Option<jaic::lints::LintLevels>, jaic_cli_args::options::CliError> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    // Without Windows' verbatim prefix, as the paths of the files the levels are asked about.
    let dir = jaic::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let Some(location) = jacket_config::locate(&jacket_config::Disk, &dir) else {
        return Ok(None);
    };
    // Not checked: the problems a check finds are `jailint`'s to report, and running them
    // compiles every path pattern of the file.
    let loaded = jacket_config::load_at(&jacket_config::Disk, location)
        .map_err(|e| jaic_cli_args::options::CliError::new(e.to_string()))?;

    jaic::lints::LintLevels::from_lint(&loaded.config.lint, loaded.dir())
        .map(Some)
        .map_err(|e| {
            jaic_cli_args::options::CliError::new(format!("in `{}`, {e}", loaded.file().display()))
        })
}

/// The cache of `root` for the library at `library`, which `options` then use: what an earlier
/// compile kept for this build of the compiler, this target and this state of the library.
/// `None` when the folder cannot be made.
fn open_cache(
    options: &mut jaic::sema::Options,
    root: &std::path::Path,
    library: &std::path::Path,
) -> Option<Arc<jaic::sema::unit_cache::UnitCache>> {
    use jaic::sema::unit_cache::{UnitCache, disk};

    let state = disk::library_key(library);
    let target = format!("{:?}-{:?}", options.os(), options.cpu()).to_lowercase();
    let store = disk::DiskStore::open(
        root,
        disk::build_stamp(jacket_config::jaic_cache_dir().ok().as_deref()),
        &target,
        state,
        CACHE_LIMIT,
    )?;
    let cache = Arc::new(UnitCache::default());

    cache.attach_disk(store, state);
    options.unit_cache = Some(cache.clone());
    options.library_state = Some(state);
    Some(cache)
}

/// A build keeps the units whose files make up one this-th of the library files it loaded: a unit
/// costs about its size to keep, so the cold build pays about 1% of its own cost for it.
const CACHE_FILL_SHARE: u64 = 60;

/// About how many bytes a cache folder may hold.
const CACHE_LIMIT: u64 = 512 << 20;

#[cfg(test)]
mod tests {
    use jaic::paths::StdlibSource;

    use super::{development_build, stdlib_note};

    #[test]
    fn a_debug_build_in_an_installation_layout_is_not_a_development_build() {
        assert!(development_build(true, StdlibSource::Checkout));
        assert!(development_build(true, StdlibSource::Variable));
        assert!(!development_build(true, StdlibSource::Executable));
        assert!(!development_build(false, StdlibSource::Checkout));
    }

    #[test]
    fn the_toolchain_row_names_a_library_that_is_not_the_installed_one() {
        assert_eq!(stdlib_note(StdlibSource::Executable), None);
        assert_eq!(
            stdlib_note(StdlibSource::Checkout).as_deref(),
            Some("stdlib from checkout")
        );
        assert_eq!(
            stdlib_note(StdlibSource::Variable).as_deref(),
            Some("custom stdlib (JAIC_STDLIB)")
        );
    }
}
