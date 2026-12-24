//! Finding and starting the tools `jacket` fronts. They stay separate programs: `jacket` looks
//! for each next to its own executable (a release archive or a Homebrew keg), never on `PATH`,
//! and starts it with the arguments it was given. Exit codes and standard streams pass through.
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

pub(crate) const JAIC: &str = "jaic";
pub(crate) const JAILINT: &str = "jailint";
pub(crate) const JAILSP: &str = "jailsp";
pub(crate) const JAIFMT: &str = "jaifmt";
pub(crate) const ALL: [&str; 4] = [JAIC, JAILINT, JAILSP, JAIFMT];

/// The file to start for `tool`: next to this executable. When there is none, the error says that `command` needs it.
pub(crate) fn locate(tool: &str, command: &str) -> Result<PathBuf, String> {
    jacket_config::tools::locate(tool).ok_or_else(|| not_installed(tool, command))
}

/// The error for `tool` missing when `command` needs it.
pub(crate) fn not_installed(tool: &str, command: &str) -> String {
    format!(
        "`{tool}` is not installed, and `{command}` needs it\nnote: jacket starts only the `{tool}` that sits next to its own executable, never one on PATH; install a release with install.sh or install.ps1 (docs/tools/install.md), or build `{tool}` into the folder that holds jacket"
    )
}

/// Why `program` did not start, naming it by its path.
pub(crate) fn not_started(program: &Path, error: &std::io::Error) -> String {
    format!(
        "could not start `{}`: {}",
        shown(program).display(),
        jaic::io_reason(error)
    )
}

/// `program` as a message names it: without the `\\?\` form Windows gives a resolved path.
fn shown(program: &Path) -> PathBuf {
    jaic::canonicalize(program).unwrap_or_else(|_| program.to_path_buf())
}

/// [`locate`], printing why it failed.
pub(crate) fn require(tool: &str, command: &str) -> Option<PathBuf> {
    match locate(tool, command) {
        Ok(path) => Some(path),
        Err(message) => {
            crate::status::error(format_args!("{message}"));
            None
        }
    }
}

fn missing(program: &OsStr, error: &std::io::Error) -> ExitCode {
    crate::status::error(format_args!(
        "could not start `{}`: {}\nnote: jacket starts only the tools that sit next to its own executable, never ones on PATH; install a release with install.sh or install.ps1 (docs/tools/install.md)",
        shown(Path::new(program)).display(),
        jaic::io_reason(error)
    ));
    ExitCode::from(127)
}

/// Replaces this process with `program` (on Windows: starts it and waits), passing its exit
/// code on.
pub(crate) fn exec(program: &OsStr, args: &[OsString]) -> ExitCode {
    exec_with_env(program, args, &[])
}

/// `JACKET_DRIVER`, which tells a `jaic` that jacket started to suggest `jacket` commands.
pub(crate) fn driver_env() -> Option<(&'static str, OsString)> {
    Some((jacket_config::env::DRIVER.name, OsString::from("jacket")))
}

/// `exec` with `env` added to the environment.
pub(crate) fn exec_with_env(
    program: &OsStr,
    args: &[OsString],
    env: &[(&str, OsString)],
) -> ExitCode {
    let mut command = Command::new(program);

    command.args(args).envs(env.iter().map(|(k, v)| (k, v)));

    // Replacing this process leaves nothing to print an update notice after the tool ends, so
    // a pending one is why jacket waits (as it does on Windows) instead.
    #[cfg(unix)]
    if !crate::update::pending() {
        use std::os::unix::process::CommandExt;
        let error = command.exec();

        return missing(program, &error);
    }

    run(program, args, env)
}

/// Starts this executable with `args` detached from this process: no standard streams or console
/// window, its own process group (so the terminal's Ctrl-C is not sent to it), not waited for beyond a thread
/// that reaps it while this process lives.
pub(crate) fn spawn_detached(args: &[OsString]) -> Result<(), String> {
    let program = std::env::current_exe()
        .map_err(|error| format!("cannot find the running jacket: {error}"))?;
    let mut command = Command::new(program);

    command
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());

    jacket_config::console::detached(&mut command);

    let mut child = command
        .spawn()
        .map_err(|error| format!("could not start it: {error}"))?;

    // Reaped by a thread while this process lives; adopted by the system after it exits.
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Starts `program`, waits, and returns its exit code.
fn run(program: &OsStr, args: &[OsString], env: &[(&str, OsString)]) -> ExitCode {
    match status(program, args, env) {
        Ok(code) => ExitCode::from(code),
        Err(error) => missing(program, &error),
    }
}

/// Runs `program` to the end with `env` added to its environment; its exit status, clamped to a byte.
pub(crate) fn status(
    program: &OsStr,
    args: &[OsString],
    env: &[(&str, OsString)],
) -> std::io::Result<u8> {
    let status = Command::new(program)
        .args(args)
        .envs(env.iter().map(|(k, v)| (k, v)))
        .status()?;
    Ok(status.code().map_or(255, |c| c.clamp(0, 255) as u8))
}

/// Starts `jacket-<name>` from `PATH`, like `cargo foo` starts `cargo-foo`.
pub(crate) fn external(name: &OsStr, args: &[OsString]) -> ExitCode {
    let mut program = OsString::from("jacket-");

    program.push(name);
    program.push(std::env::consts::EXE_SUFFIX);

    if jacket_config::tools::on_path(Path::new(&program)).is_none() {
        crate::status::error(format_args!(
            "no such command: `{}`\nhelp: `jacket --help` lists the commands; other commands are programs called `jacket-<name>` on PATH",
            name.to_string_lossy()
        ));
        return ExitCode::from(2);
    }

    exec(&program, args)
}
