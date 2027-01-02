//! `jacket`: one front door to `jaic`, `jailint`, `jaifmt` and `jailsp`. See
//! `docs/tools/jacket.md`.
//!
//! The tools stay separate programs, found next to this executable (or on `PATH`). A command
//! that belongs to one of them is handed to it before clap sees the arguments, so the tool's own
//! flags work exactly as they do when it is run alone.
#![forbid(unsafe_code)]
mod android;
mod cli;
mod commands;
mod compile;
mod debug;
mod debugger;
mod doc;
mod identity;
mod ios;
mod migrate;
mod output;
mod profile;
mod project;
mod shown;
mod status;
mod target;
mod target_words;
mod test;
mod toolchain;
mod tools;
mod update;
mod upgrade;
mod watch;
mod web;
mod workspace;

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use clap::Parser;
use cli::{Cli, Command, TOOL_COMMANDS};
use jacket_config::Disk;
use jacket_config::run_bin;
use jacket_dep::{deb, dep, git, markup, net, parallel, prerequisite, staging};

fn main() -> ExitCode {
    jaic_toolchain::stop_with_parent::install();

    let args: Vec<OsString> = std::env::args_os().skip(1).collect();

    update::begin(&args);
    let code = run(args);

    update::show();
    code
}

fn run(args: Vec<OsString>) -> ExitCode {
    let Ok(mut cwd) = std::env::current_dir() else {
        crate::status::error("cannot read the current directory");
        return ExitCode::from(2);
    };
    let (args, package) = match workspace::take_package(args) {
        Ok(taken) => taken,
        Err(error) => return commands::fail(error),
    };

    // `-p NAME` runs the command from that member's folder, as if `cd` had been used.
    if let Some(name) = package {
        let moved = workspace::member_dir(&cwd, &name).and_then(|dir| {
            std::env::set_current_dir(&dir)
                .map_err(|e| format!("cannot enter {}: {e}", dir.display()))
                .map(|()| dir)
        });

        match moved {
            Ok(dir) => cwd = dir,
            Err(error) => return commands::fail(error),
        }
    } else if let Some(code) = workspace::fan_out(&args, &cwd) {
        return code;
    }

    if let Some(command) = args.first().and_then(|a| a.to_str())
        && TOOL_COMMANDS.contains(&command)
    {
        return tool_command(command, &args[1..], &cwd);
    }

    let testing = matches!(
        args.first().and_then(|a| a.to_str()),
        Some("test" | "bench")
    );
    let args = if testing {
        cli::test_args(args)
    } else {
        args
    };
    let cli = match Cli::try_parse_from(std::iter::once(OsString::from("jacket")).chain(args)) {
        Ok(cli) => cli,
        Err(error) => clap_exit(&error),
    };

    match cli.command {
        Command::Test(test) => test::run(&test, &cwd, None),
        Command::Bench(bench) => test::run(&bench.test, &cwd, Some(&bench)),
        Command::New {
            name,
            lib,
            no_git,
        } => commands::new(&name, lib, !no_git),
        Command::Init {
            lib,
            no_git,
        } => commands::init(lib, !no_git),
        Command::Doc(args) => doc::run(&args, &cwd),
        Command::Config {
            action,
        } => commands::config(action, &cwd),
        Command::Migrate(args) => migrate::run(&args, &cwd),
        Command::Toolchain {
            action,
        } => commands::toolchain(action, &cwd),
        Command::Dep {
            action,
        } => dep::run(action, &cwd),
        Command::Clean(args) => commands::clean(&args, &cwd),
        Command::Version => commands::version(),
        Command::Debugger => debugger::run(),
        Command::Completions {
            shell,
            tool,
        } => commands::completions(shell, tool),
        Command::Explain {
            code,
        } => commands::explain(code.as_deref()),
        Command::Upgrade {
            version,
            check,
            yes,
        } => upgrade::run(&upgrade::Options {
            version,
            check,
            yes,
        }),
        Command::UpdateCheck => update::check(),
        Command::External(external) => tools::external(&external[0], &external[1..]),
        // Handled above, before clap saw them.
        _ => ExitCode::from(2),
    }
}

/// Ends as `error` says. Help and the version are the output asked for, which clap would otherwise drop
/// without a word when it cannot be written.
fn clap_exit(error: &clap::Error) -> ! {
    if error.use_stderr() {
        error.exit();
    }

    let printed = error
        .print()
        .and_then(|()| std::io::Write::flush(&mut std::io::stdout()));

    jaic::stdout::finish_or_exit(printed, 1);
    std::process::exit(0);
}

/// `command` is one of [`TOOL_COMMANDS`]; `args` are everything after it.
fn tool_command(command: &str, args: &[OsString], cwd: &Path) -> ExitCode {
    let raw = match command {
        "jaic" => Some(tools::JAIC),
        "jailint" => Some(tools::JAILINT),
        "jailsp" => Some(tools::JAILSP),
        "jaifmt" => Some(tools::JAIFMT),
        _ => None,
    };

    if let Some(tool) = raw {
        return match tools::require(tool, &format!("jacket {command}")) {
            Some(program) => tools::exec(program.as_os_str(), args),
            None => ExitCode::from(127),
        };
    }

    // `jailint` reads the same file and prints its own notes.
    let loaded = match project::load_with(cwd, command != "lint") {
        Ok(loaded) => loaded,
        Err(error) => {
            crate::status::error(format_args!("{error}"));
            return ExitCode::from(2);
        }
    };

    if let Some(loaded) = &loaded
        && let Err(error) = project::check_toolchain(loaded)
    {
        return commands::fail(error);
    }

    if matches!(command, "build" | "check" | "run" | "watch" | "debug")
        && let Some(loaded) = &loaded
        && let Err(error) = dep::require_checked_out(&loaded.config, loaded.dir())
    {
        crate::status::error(format_args!("{error}"));
        return ExitCode::from(2);
    }

    match command {
        "lint" => return run_tool(tools::JAILINT, "lint", args),
        "fmt" => return run_tool(tools::JAIFMT, "fmt", args),
        "lsp" => return run_tool(tools::JAILSP, "lsp", args),
        _ => {}
    }

    let (args, selected) = match profile::take(args, loaded.as_ref().map(|l| &l.config)) {
        Ok(taken) => taken,
        Err(error) => return commands::fail(error),
    };

    if selected.print {
        jaic::stdout::write_or_exit(&selected.resolved.show(), 1);
        return ExitCode::SUCCESS;
    }

    let fs = Disk;
    let ctx = compile::Context {
        loaded: loaded.as_ref(),
        cwd,
        fs: &fs,
        profile: &selected.resolved,
    };

    match command {
        "build" if android::selected(&args) => android::build(&args, &ctx),
        "build" if ios::selected(&args) => ios::build(&args, &ctx),
        "build" if web::selected(&args) => web::build(&args, &ctx),
        "build" => run_jaic(false, &args, &ctx),
        "check" if android::selected(&args) => run_jaic(true, &android::for_check(&args), &ctx),
        "check" if ios::selected(&args) => run_jaic(true, &ios::for_check(&args), &ctx),
        "check" if web::selected(&args) => run_jaic(true, &web::for_check(&args), &ctx),
        "check" => run_jaic(true, &args, &ctx),
        "watch" => watch::run(&args, &ctx),
        "debug" => debug::run(&args, &ctx),
        _ => match built_only(&args) {
            Some(error) => commands::fail(error),
            None => run_program(&args, &ctx),
        },
    }
}

/// The error for `jacket run` with a `--target` whose app only `jacket build` can make: nothing
/// here installs it on a device or serves its page.
fn built_only(args: &[OsString]) -> Option<String> {
    let (name, app, next) = [
        ("android", "Android apps", "install the APK with `adb`"),
        ("ios", "iOS apps", "install the `.app` on the device"),
        (
            "ios-simulator",
            "iOS apps",
            "install the `.app` with `xcrun simctl`",
        ),
        ("web", "web pages", "serve the folder it names"),
        ("web64", "web pages", "serve the folder it names"),
    ]
    .into_iter()
    .find(|(name, ..)| target_words::selected(args, name))?;

    Some(format!(
        "`jacket run` doesn't start {app}\nhelp: `jacket build --target {name}`, then {next}"
    ))
}

/// Starts `tool` with `args`, or says it cannot be found.
fn run_tool(tool: &str, command: &str, args: &[OsString]) -> ExitCode {
    match tools::require(tool, &format!("jacket {command}")) {
        Some(program) => tools::exec(program.as_os_str(), args),
        None => ExitCode::from(127),
    }
}

fn run_jaic(check: bool, args: &[OsString], ctx: &compile::Context) -> ExitCode {
    build_with(check, args, ctx, &mut |jaic, argv, env, replace| {
        if replace {
            return tools::exec_with_env(jaic.as_os_str(), argv, env);
        }

        match tools::status(jaic.as_os_str(), argv, env) {
            Ok(code) => ExitCode::from(code),
            Err(error) => {
                crate::status::error(tools::not_started(jaic, &error));
                ExitCode::from(127)
            }
        }
    })
}

/// Starts `jaic` for a build: `launch` gets the compiler, its command line, its environment and
/// whether nothing of jacket's is left to do afterwards (so it may replace this process).
pub(crate) type Launch<'a> =
    dyn FnMut(&Path, &[OsString], &[(&'static str, OsString)], bool) -> ExitCode + 'a;

/// What a build needs around `jaic` (the output folder, the toolchain's environment); `launch`
/// starts the compiler itself.
pub(crate) fn build_with(
    check: bool,
    args: &[OsString],
    ctx: &compile::Context,
    launch: &mut Launch,
) -> ExitCode {
    let Some(jaic) = tools::require(
        tools::JAIC,
        if check {
            "jacket check"
        } else {
            "jacket build"
        },
    ) else {
        return ExitCode::from(127);
    };
    let expansion = match target::expand_command(args, ctx.loaded.map(|loaded| &loaded.config)) {
        Ok(expansion) => expansion,
        Err(error) => return commands::fail(error),
    };
    let mut argv = match compile::jaic_argv(check, &expansion.args, ctx) {
        Ok(argv) => argv,
        Err(error) => return commands::fail(error),
    };
    let mut env = project_name_env(ctx);

    let session = match open_output(&argv, ctx) {
        Ok(session) => session,
        Err(error) => return commands::fail(error),
    };

    if !check {
        env.extend(toolchain::line::env(&jaic));
    }

    let Some(session) = session else {
        return launch(&jaic, &argv, &env, true);
    };
    let build = match place_output(&session, &jaic, &expansion, ctx, &mut argv) {
        Ok(build) => build,
        Err(error) => return commands::fail(error),
    };
    let code = launch(&jaic, &argv, &env, false);

    drop(build);
    session.finish();
    code
}

/// The output folder, open, when this build writes output jacket places there: a build whose
/// arguments name no output folder of their own. A project's folder is beside its `jacket.toml`;
/// without one it is beside the entry file.
fn open_output(
    argv: &[OsString],
    ctx: &compile::Context,
) -> Result<Option<output::Session>, String> {
    if !compile::placement(argv).output {
        return Ok(None);
    }

    if let Some(loaded) = ctx.loaded {
        return output::Session::open(loaded.dir(), Some(&loaded.config), ctx.cwd).map(Some);
    }

    let Some(input) = compile::named_input(argv) else {
        return Ok(None);
    };
    let Some(dir) = ctx.cwd.join(input).parent().map(Path::to_path_buf) else {
        return Ok(None);
    };

    output::Session::open(&dir, None, ctx.cwd).map(Some)
}

/// Claims the build's entries in `session` and adds the flags that send jaic's output there.
fn place_output<'a>(
    session: &'a output::Session,
    jaic: &Path,
    expansion: &target::Expansion,
    ctx: &compile::Context,
    argv: &mut Vec<OsString>,
) -> Result<output::Build<'a>, String> {
    let placement = compile::placement(argv);
    let platform = output::platform(expansion.target.as_ref(), argv);
    let build = session.build(jaic, &platform, &ctx.profile.name, argv)?;

    argv.splice(0..0, build.flags(placement.intermediate));
    compile::place_profile(
        argv,
        ctx.profile,
        build.out.dir(),
        placement.intermediate.then(|| build.cache.dir()),
    );
    Ok(build)
}

/// What every `jaic` jacket starts is told: `JACKET_DRIVER`, so its suggestions are `jacket`
/// commands, and `JACKET_PROJECT`, the name its build status gives the project (its directory's).
fn project_name_env(ctx: &compile::Context) -> Vec<(&'static str, OsString)> {
    let project = ctx
        .loaded
        .and_then(|loaded| loaded.dir().file_name())
        .map(|name| (jacket_config::env::PROJECT.name, name.to_os_string()));

    tools::driver_env().into_iter().chain(project).collect()
}

/// Why `jacket run` cannot start `exe`: `target` has no runner. A triple named on the command line
/// gets a `[target]` table to copy.
fn no_runner(target: &target::Target, exe: &Path, cwd: &Path) -> String {
    let at = shown::path(exe, cwd);

    if target.project || target.board.is_some() {
        let name = &target.name;

        return format!(
            "target `{name}` has no runner, so jacket cannot run what it built\nhelp: set `runner` under `[target.{name}]` in jacket.toml; the program is at {at}"
        );
    }

    let triple = target.triple.as_deref().unwrap_or(&target.name);
    let runner = if triple.starts_with("wasm") {
        "wasmtime {exe}"
    } else {
        "PROGRAM {exe}"
    };

    format!(
        "`{triple}` is not this machine's target, so jacket cannot run what it built\nhelp: name a runner for it in jacket.toml, then run with `--target NAME`:\n      [target.NAME]\n      triple = \"{triple}\"\n      runner = \"{runner}\"\nnote: the program is at {at}"
    )
}

/// The command line as typed.
fn typed_command() -> Vec<OsString> {
    std::iter::once(OsString::from("jacket"))
        .chain(std::env::args_os().skip(1))
        .collect()
}

/// `jacket run`: build with jaic, then start the executable with the arguments after `--`.
fn run_program(args: &[OsString], ctx: &compile::Context) -> ExitCode {
    let (jaic_args, program_args) = compile::split_run(args);
    let (jaic_args, bin) = match run_bin::take(jaic_args) {
        Ok(taken) => taken,
        Err(error) => return commands::fail(error),
    };
    let expansion =
        match target::expand_command(&jaic_args, ctx.loaded.map(|loaded| &loaded.config)) {
            Ok(expansion) => expansion,
            Err(error) => return commands::fail(error),
        };
    let mut argv = match compile::jaic_argv(false, &expansion.args, ctx) {
        Ok(argv) => argv,
        Err(error) => return commands::fail(error),
    };
    let Some(jaic) = tools::require(tools::JAIC, "jacket run") else {
        return ExitCode::from(127);
    };
    let runs_itself = argv
        .iter()
        .any(|a| a == "-interp" || a == "-check" || a == "-help" || a == "-version");
    let mut env = project_name_env(ctx);

    if runs_itself {
        // Interpreting a build file, jaic chooses the program, by this command line.
        if argv.iter().any(|a| a == "-interp") {
            let words: Vec<String> = typed_command()
                .iter()
                .map(|word| word.to_string_lossy().into_owned())
                .collect();

            env.push((
                jacket_config::env::RUN_COMMAND.name,
                words.join("\n").into(),
            ));
        }

        return tools::exec_with_env(jaic.as_os_str(), &argv, &env);
    }

    env.extend(toolchain::line::env(&jaic));

    let session = match open_output(&argv, ctx) {
        Ok(session) => session,
        Err(error) => return commands::fail(error),
    };
    let build = match session
        .as_ref()
        .map(|session| place_output(session, &jaic, &expansion, ctx, &mut argv))
        .transpose()
    {
        Ok(build) => build,
        Err(error) => return commands::fail(error),
    };

    // The build may be a metaprogram that names its own executable, so ask jaic what it wrote.
    let report = match &build {
        Some(build) => build.cache.dir().join("exe.txt"),
        None => std::env::temp_dir().join(format!("jacket-exe-{}.txt", std::process::id())),
    };
    let _ = std::fs::remove_file(&report);

    env.push((
        jacket_config::env::REPORT_EXE.name,
        report.clone().into_os_string(),
    ));
    let started = tools::status(jaic.as_os_str(), &argv, &env);
    let reported = compile::reported_executables(&report);
    let _ = std::fs::remove_file(&report);

    // The intermediates are done with; the products stay claimed while the program runs.
    let out = build.map(|build| {
        drop(build.cache);
        build.out
    });

    if let Some(session) = &session {
        session.finish();
    }

    match started {
        Ok(0) => {}
        Ok(code) => return ExitCode::from(code),
        Err(error) => {
            crate::status::error(tools::not_started(&jaic, &error));
            return ExitCode::from(127);
        }
    }

    let typed = typed_command();
    let exe = match reported.and_then(|all| {
        run_bin::choose(all, bin.as_deref(), &typed, |exe| {
            crate::shown::path(exe, ctx.cwd)
        })
    }) {
        Ok(exe) => exe,
        Err(error) => return commands::fail(error),
    };

    if let Some(color) = status::lines(&argv) {
        status::running(&crate::shown::path(&exe, ctx.cwd), color);
    }

    let start = |program: &std::ffi::OsStr, args: &[OsString]| {
        start_program(program, args, session.as_ref())
    };
    let Some(target) = expansion.target else {
        return start(exe.as_os_str(), program_args);
    };
    let target = match target.with_sysroot() {
        Ok(target) => target,
        Err(message) => return commands::fail(message),
    };
    let Some(command) = target.command(&exe) else {
        let named_only = target.triple.is_none() && target.board.is_none();

        if named_only || target.runs_on(jaic::target::Target::host()) {
            return start(exe.as_os_str(), program_args);
        }

        return commands::fail(no_runner(&target, &exe, ctx.cwd));
    };

    if !program_args.is_empty() {
        return commands::fail(format!(
            "target `{}` runs the program through its runner, which passes it no arguments",
            target.name
        ));
    }

    let code = start(&command[0], &command[1..]);

    drop(out);
    code
}

/// Starts the program `jacket run` built. On Unix it replaces this process, and the output
/// folder's lock goes with it, so the folder the program runs from stays claimed until it ends;
/// on Windows this process waits for it, holding the claim itself.
fn start_program(
    program: &std::ffi::OsStr,
    args: &[OsString],
    session: Option<&output::Session>,
) -> ExitCode {
    #[cfg(unix)]
    if let Some(session) = session
        && let Err(error) = session.keep_across_exec()
    {
        return commands::fail(error);
    }

    #[cfg(not(unix))]
    let _ = session;

    // The program may run for a long time, or take over the terminal: the notice comes first.
    update::show();
    tools::exec(program, args)
}
