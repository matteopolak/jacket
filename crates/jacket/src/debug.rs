//! `jacket debug`: build the program, start `lldb-dap` and serve the editor on the standard
//! streams (`jaic_debug::native`).
use std::ffi::OsString;
use std::hash::BuildHasher;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::{ExitCode, Stdio};

use jaic::debug_table::Table;
use jaic_debug::native::{self, Built, lldb_dap};
use serde_json::{Value, json};

use crate::{commands, compile, run_bin, target, tools};

/// A folder of the system's temporary one that this session alone made: its name cannot be
/// guessed, no one else can read it or put files into it, and it goes when this is dropped.
/// Programs are built into one and run from it.
struct PrivateFolder(PathBuf);

impl PrivateFolder {
    fn new() -> Result<Self, String> {
        // A hasher's keys are the system's random numbers.
        let name = std::hash::RandomState::new().hash_one(std::process::id());
        let path = std::env::temp_dir().join(format!("jacket-debug-{name:016x}"));
        #[cfg_attr(
            not(unix),
            expect(unused_mut, reason = "only Unix has permission bits to set")
        )]
        let mut builder = std::fs::DirBuilder::new();

        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);

        // Not recursive, so one that is there already is an error and not used.
        builder
            .create(&path)
            .map_err(|e| format!("cannot create {}: {e}", path.display()))?;

        Ok(Self(path))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for PrivateFolder {
    fn drop(&mut self) {
        // What stays behind is in the temporary folder, which the system empties.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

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
        let mut own = None;
        let report = match &build {
            Some(build) => build.cache.dir().join("debug-exe.txt"),
            // With no output folder of the project's, one for this build's report alone.
            None => own
                .insert(PrivateFolder::new()?)
                .path()
                .join("debug-exe.txt"),
        };
        let types = report.with_extension("types");
        let _ = std::fs::remove_file(&report);
        // A table left by an earlier build is not one of this build's program.
        let _ = std::fs::remove_dir_all(&types);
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
        // Read while the output folder is still claimed: the next build of it empties the tables.
        let table = Table::read(&program, &types)?;

        drop(build);

        if let Some(session) = &session {
            session.finish();
        }

        // The protocol is JSON, which has no way to carry a path that is not UTF-8.
        let utf8 = |what: &str, path: &Path| {
            path.to_str().map(str::to_string).ok_or_else(|| {
                format!(
                    "{what} `{}` is not UTF-8, which the debug protocol cannot carry",
                    path.display()
                )
            })
        };
        let program = utf8("the path of the program", &program)?;
        let cwd = match launch["cwd"] {
            Value::Null => Some(utf8("the working directory", self.ctx.cwd)?),
            _ => None,
        };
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
            defaults: json!({"args": args, "cwd": cwd}),
            fixed: Value::Null,
        })
    }
}

/// The one test `jacket test <args>` selects, built and started as `jacket test` does it.
struct Test<'a> {
    args: &'a [OsString],
    /// Where it is built, for as long as the session lasts.
    folder: Option<PrivateFolder>,
}

impl Test<'_> {
    fn build(&mut self, launch: &Value, console: &mut String) -> Result<Built, String> {
        // A new one for each launch, so nothing of an earlier one is taken for this one's.
        let folder = self.folder.insert(PrivateFolder::new()?).path();

        let types = folder.join("types");
        let jacket = std::env::current_exe().map_err(|e| format!("cannot find jacket: {e}"))?;
        let output = std::process::Command::new(&jacket)
            .arg("test")
            .args(self.args)
            .env(jacket_config::env::DEBUG_TEST_DIR.name, folder)
            .env(jacket_config::env::DEBUG_TYPES.name, &types)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| tools::not_started(&jacket, &e))?;

        console.push_str(&String::from_utf8_lossy(&output.stdout));
        console.push_str(&String::from_utf8_lossy(&output.stderr));

        let description = std::fs::read(folder.join(crate::test::DESCRIPTION))
            .ok()
            .filter(|_| output.status.success())
            .and_then(|text| serde_json::from_slice::<Value>(&text).ok())
            .ok_or("there is no test to debug; the debug console says why")?;
        let text = |name: &str| {
            description[name].as_str().ok_or_else(|| {
                format!("the test's {name} is not UTF-8, which the debug protocol cannot carry")
            })
        };
        let program = text("program")?.to_string();
        let table = Table::read(Path::new(&program), &types)?;
        let cwd = text("cwd")?;

        Ok(Built {
            program,
            table,
            defaults: json!({"cwd": cwd}),
            // The arguments name the test; the editor's environment adds to the test's.
            fixed: json!({
                "args": description["args"],
                "env": environment(&description["env"], &launch["env"]),
            }),
        })
    }
}

/// The `NAME=value` entries of `test`'s variables and then the editor's, which may be a list of
/// them or an object.
fn environment(test: &Value, editor: &Value) -> Vec<String> {
    let entries = |variables: &Value| -> Vec<String> {
        match variables {
            Value::Object(map) => map
                .iter()
                .filter_map(|(name, value)| Some(format!("{name}={}", value.as_str()?)))
                .collect(),
            Value::Array(list) => list
                .iter()
                .filter_map(|entry| entry.as_str().map(str::to_string))
                .collect(),
            _ => Vec::new(),
        }
    };
    let mut all = entries(test);

    all.extend(entries(editor));
    all
}

/// Serves the editor, building with `build` at each `launch`.
fn serve(adapter: &Path, build: &mut native::Build) -> ExitCode {
    let mut lldb = match lldb_dap::start(adapter) {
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
        build,
    );

    // The adapter ends with its input; one that does not is not left behind.
    let _ = lldb.kill();
    let _ = lldb.wait();

    match served {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => commands::fail(format!("the debug session ended: {error}")),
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

/// `jacket debug --test <jacket test's arguments>`.
fn run_test(args: &[OsString]) -> ExitCode {
    let adapter = match lldb_dap::find() {
        Ok(adapter) => adapter,
        Err(error) => return fail(error),
    };
    let mut test = Test {
        args,
        folder: None,
    };

    serve(&adapter, &mut |launch, console| test.build(launch, console))
}

pub(crate) fn run(args: &[OsString], ctx: &compile::Context) -> ExitCode {
    if let Some((first, rest)) = args.split_first()
        && first == "--test"
    {
        return run_test(rest);
    }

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

    serve(&adapter, &mut |launch, console| {
        command.build(launch, console)
    })
}
