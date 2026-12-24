//! `jacket debug`: build the program, start `lldb-dap` and serve the editor on the standard
//! streams (`jaic_debug::native`).
use std::ffi::OsString;
use std::io::IsTerminal;
use std::path::Path;
use std::process::{ExitCode, Stdio};

use jaic::debug_table::Table;
use jaic_debug::native::{self, Built, lldb_dap};
use serde_json::{Value, json};

use crate::{commands, compile, run_bin, target, tools};

/// What the command line says about the program, before the editor says anything.
struct Command<'a, 'c> {
    jaic: &'a Path,
    argv: &'a [OsString],
    env: &'a [(&'static str, OsString)],
    expansion: &'a target::Expansion,
    bin: Option<&'a str>,
    program_args: &'a [OsString],
    ctx: &'a compile::Context<'c>,
}

impl Command<'_, '_> {
    /// Builds with jaic, its output collected into `console`: the standard streams are the
    /// protocol's. `launch` is the editor's request, which may name the program.
    ///
    /// The output folder is claimed only while the build writes it, not while the program is
    /// debugged: a session can last for hours, and another one must be able to start. A build
    /// replaces a file that is running rather than writing into it.
    fn build(&self, launch: &Value, console: &mut String) -> Result<Built, String> {
        let mut argv = self.argv.to_vec();
        let session = crate::open_output(&argv, self.ctx)?;
        let build = session
            .as_ref()
            .map(|session| {
                crate::place_output(session, self.jaic, self.expansion, self.ctx, &mut argv)
            })
            .transpose()?;
        let report = match &build {
            Some(build) => build.cache.dir().join("debug-exe.txt"),
            None => {
                std::env::temp_dir().join(format!("jacket-debug-exe-{}.txt", std::process::id()))
            }
        };
        let types = report.with_extension("types");
        let _ = std::fs::remove_file(&report);
        let output = std::process::Command::new(self.jaic)
            .args(&argv)
            .envs(self.env.iter().map(|(name, value)| (name, value)))
            .env(jacket_config::env::REPORT_EXE.name, &report)
            .env(jacket_config::env::DEBUG_TYPES.name, &types)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| tools::not_started(self.jaic, &e))?;
        let reported = compile::reported_executables(&report);
        let _ = std::fs::remove_file(&report);

        drop(build);

        if let Some(session) = &session {
            session.finish();
        }

        console.push_str(&String::from_utf8_lossy(&output.stdout));
        console.push_str(&String::from_utf8_lossy(&output.stderr));

        if !output.status.success() {
            return Err("the build failed; the debug console has the compiler's messages".into());
        }

        let bin = launch["bin"].as_str().or(self.bin);
        let typed: Vec<OsString> = std::iter::once(OsString::from("jacket"))
            .chain(std::env::args_os().skip(1))
            .collect();
        let program = run_bin::choose(reported?, bin, &typed, |exe| {
            crate::shown::path(exe, self.ctx.cwd)
        })?;
        let table = Table::read(&program, &types)?;
        // `run` refused an argument that is not UTF-8.
        let args: Vec<&str> = self
            .program_args
            .iter()
            .filter_map(|a| a.to_str())
            .collect();

        Ok(Built {
            program,
            table,
            // What the editor leaves out of its request is as `jacket run` would have it.
            defaults: json!({"args": args, "cwd": self.ctx.cwd}),
        })
    }
}

/// Fails with `message` on the error stream and, for an editor on the standard streams, as the
/// answer to its first request.
fn fail(message: String) -> ExitCode {
    let input = std::io::stdin();

    if !input.is_terminal() {
        // An editor that has already gone reads nothing; the error stream still says why.
        let _ = native::refuse(input.lock(), std::io::stdout().lock(), &message);
    }

    commands::fail(message)
}

pub(crate) fn run(args: &[OsString], ctx: &compile::Context) -> ExitCode {
    let (jaic_args, program_args) = compile::split_run(args);
    let (jaic_args, bin) = match run_bin::take(jaic_args) {
        Ok(taken) => taken,
        Err(error) => return commands::fail(error),
    };
    let expansion = match target::expand(&jaic_args, ctx.loaded.map(|loaded| &loaded.config)) {
        Ok(expansion) => expansion,
        Err(error) => return commands::fail(error),
    };

    if expansion.target.is_some() {
        return commands::fail(
            "`jacket debug` debugs programs of this machine, so it takes no target",
        );
    }

    let argv = match compile::jaic_argv(false, &expansion.args, ctx) {
        Ok(argv) => argv,
        Err(error) => return commands::fail(error),
    };

    for flag in ["-interp", "-check", "-no_debug_info"] {
        if argv.iter().any(|a| a == flag) {
            return commands::fail(format!(
                "`jacket debug` needs a built program with debug information, which `{flag}` leaves out"
            ));
        }
    }

    // The protocol is JSON: an argument that is not UTF-8 would reach the program changed.
    if let Some(argument) = program_args.iter().find(|a| a.to_str().is_none()) {
        return fail(format!(
            "`jacket debug` can only give a program arguments that are UTF-8, and `{}` is not",
            argument.to_string_lossy()
        ));
    }

    let Some(jaic) = tools::require(tools::JAIC, "jacket debug") else {
        return ExitCode::from(127);
    };
    let adapter = match lldb_dap::find() {
        Ok(adapter) => adapter,
        Err(error) => return fail(error),
    };
    let mut env = crate::project_name_env(ctx);

    env.extend(crate::toolchain::line::env(&jaic));

    let command = Command {
        jaic: &jaic,
        argv: &argv,
        env: &env,
        expansion: &expansion,
        bin: bin.as_deref(),
        program_args,
        ctx,
    };
    let mut lldb = match lldb_dap::start(&adapter) {
        Ok(lldb) => lldb,
        Err(error) => return fail(error),
    };
    let from_lldb = lldb.stdout.take().expect("the stream is piped");
    let to_lldb = lldb.stdin.take().expect("the stream is piped");
    let served = native::serve(
        std::io::stdin(),
        std::io::stdout(),
        from_lldb,
        to_lldb,
        &mut |launch, console| command.build(launch, console),
    );

    // The adapter ends with its input; one that does not is not left behind.
    let _ = lldb.kill();
    let _ = lldb.wait();

    match served {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => commands::fail(format!("the debug session ended: {error}")),
    }
}
