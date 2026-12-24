//! Golden-output tests (`tests/name.jai` with the expected output in a block at the end of the
//! file, see `jaic::test_expectations`) and compile-fail tests (`tests/compile_fail/name.jai`,
//! whose block holds the diagnostics).
//!
//! Output is compared after `\r\n` becomes `\n`. In a compile-fail test's diagnostics the
//! test's folder is written `$DIR`, the standard library's `$STDLIB` and the project folder's
//! `$ROOT`, so expected output does not depend on where the repository is. `--accept` rewrites
//! the block with what the program printed instead of comparing (for a golden test, the
//! sections that exist).
use std::path::{Path, PathBuf};
use std::time::Duration;

use jaic::test_expectations::{Expectations, Stream};

use super::build::{Toolchain, compile_output, path_text, program_and_args, stage_dlls};
use super::deps_store::Program;
use super::exec::{self, Ending, Invocation, Limits, Live, OutputOneStart};
use super::jobs::ending_text;
use super::options::TestOptions;
use super::shared::{Flavor, Group, Shared, Task, Unit};

/// How a golden or compile-fail test went.
#[derive(Debug, Default)]
pub(crate) struct Checked {
    pub passed: bool,
    /// Why it failed: a diff, a status, compile errors.
    pub problems: Vec<String>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub timed_out: bool,
    /// The program died of a fault.
    pub crashed: bool,
    pub accepted: Vec<PathBuf>,
    /// Failed checks the program reported, shown like a unit test's.
    pub failures: Vec<exec::Failure>,
    /// Expected-output files written because they did not exist yet.
    pub created: Vec<PathBuf>,
}

impl Checked {
    /// Notes that the expected output in `source` was rewritten (once, however many sections).
    fn accept(&mut self, source: &Path) {
        if !self.accepted.iter().any(|done| done == source) {
            self.accepted.push(source.to_path_buf());
        }
    }
}

fn normalized(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

/// Whether a golden program's output is checked, or with `accept` rewritten, against its
/// expected output (`present`). A program with no such section is not checked, and `accept`
/// does not create one. A crash prints a native stack with addresses that change from run to
/// run, so `accept` leaves the section a crashing program has as it is (`crashed`).
///
/// ```ignore
/// assert!(!compares_stream(false, true, false));
/// ```
fn compares_stream(present: bool, accept: bool, crashed: bool) -> bool {
    present && !(accept && crashed)
}

/// The expected output in `source`, or why it does not read.
fn expectations(source: &Path) -> Result<Expectations, String> {
    let text = std::fs::read_to_string(source)
        .map_err(|e| format!("could not read {}: {e}", source.display()))?;

    Expectations::parse(&text).map_err(|problem| {
        format!(
            "the expected output at the end of {}: {problem}",
            file_name(source)
        )
    })
}

/// Rewrites the expected output in `source` with `change`.
fn rewrite(source: &Path, change: impl FnOnce(&mut Expectations)) -> Result<(), String> {
    let mut found = expectations(source)?;

    change(&mut found);
    std::fs::write(source, found.render()).map_err(|e| {
        format!(
            "cannot rewrite {}: {}",
            file_name(source),
            jaic::io_reason(&e)
        )
    })
}

/// Compares `got` to the expected output of `stream` in `source` (or to any alternative of it),
/// or writes it there with `accept`; `accept` writes only an output that none of the existing
/// ones has, so a passing golden is never rewritten.
fn expect_text(
    source: &Path,
    stream: Stream,
    got: &str,
    what: &str,
    accept: bool,
    checked: &mut Checked,
) {
    let found = match expectations(source) {
        Ok(found) => found,
        Err(problem) => {
            checked.problems.push(problem);
            return;
        }
    };
    let outputs: Vec<String> = found
        .outputs(stream)
        .into_iter()
        .map(|text| normalized(text.as_bytes()))
        .collect();

    if accept {
        if outputs.iter().any(|want| want == got) {
            return;
        }

        match rewrite(source, |found| found.set_output(stream, got)) {
            Ok(()) => checked.accept(source),
            Err(problem) => checked.problems.push(problem),
        }

        return;
    }

    if !outputs.iter().any(|want| want == got) {
        let want = outputs.first().map_or("", String::as_str);
        let more = match outputs.len() {
            0 | 1 => String::new(),
            n => format!(" and {} alternative output(s)", n - 1),
        };

        checked.problems.push(format!(
            "{what} differs from the expected output in {}{more}:\n{}",
            file_name(source),
            super::diff::lines(want, got)
        ));
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// How to run `source`: `jaic -interp` on it, or the program built from it in `work`. A
/// compile error is the `Err`.
pub(super) fn invocation(
    source: &Path,
    root_flags: &[String],
    toolchain: &Toolchain,
    work: &Path,
    cwd: &Path,
) -> Result<Invocation, String> {
    built(source, root_flags, toolchain, work, cwd, true).map(|built| built.invocation)
}

/// The executable of the program `source` builds to (not a compile-time-only or interpreted one),
/// for a caller that starts it with arguments of its own.
pub(super) fn executable(
    source: &Path,
    root_flags: &[String],
    toolchain: &Toolchain,
    work: &Path,
    cwd: &Path,
) -> Result<PathBuf, String> {
    let built = built(source, root_flags, toolchain, work, cwd, true)?;

    match built.exe {
        Some(exe) if !built.compile_time_only => Ok(exe),
        _ => Err("it built no program".into()),
    }
}

/// A golden program ready to run, and what the compiler printed building it.
struct Built {
    /// The executable, when one was built.
    exe: Option<PathBuf>,
    invocation: Invocation,
    /// The compiler's standard output and error (the warnings); empty when interpreted.
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    /// Building made no executable: the program did all its work at compile time (a metaprogram
    /// with `#run` and no `main`), so what the compiler printed is its output.
    compile_time_only: bool,
}

/// Where the program reports what it ran, when coverage is measured.
fn coverage_env(toolchain: &Toolchain) -> Vec<(String, String)> {
    toolchain
        .coverage_dir
        .iter()
        .map(|dir| {
            (
                jacket_config::env::COVERAGE_DIR.name.to_string(),
                path_text(dir),
            )
        })
        .chain(toolchain.jaic_env())
        .collect()
}

/// `invocation`, with the compiler's output when the program was built. `quiet` is jaic's
/// `-quiet`, which also hides warnings.
fn built(
    source: &Path,
    root_flags: &[String],
    toolchain: &Toolchain,
    work: &Path,
    cwd: &Path,
    quiet: bool,
) -> Result<Built, String> {
    let quiet: Vec<&str> = if quiet {
        vec!["-quiet"]
    } else {
        Vec::new()
    };

    if toolchain.interp {
        let mut args = vec![source.to_string_lossy().into_owned(), "-interp".into()];

        args.extend(quiet.iter().map(ToString::to_string));

        if toolchain.coverage {
            args.push("-coverage".into());
        }

        args.extend(toolchain.flags.iter().cloned());
        args.extend(root_flags.iter().cloned());
        args.extend(toolchain.deps_args(Program::File(source), root_flags, false)?);

        return Ok(Built {
            exe: None,
            invocation: Invocation {
                program: toolchain.jaic.clone(),
                args,
                cwd: cwd.to_path_buf(),
                env: coverage_env(toolchain)
                    .into_iter()
                    .chain(toolchain.jaic_env())
                    .collect(),
                ..Invocation::default()
            },
            stdout: Vec::new(),
            stderr: Vec::new(),
            compile_time_only: false,
        });
    }

    let stem = file_name(&source.with_extension(""));
    let exe = work.join(format!("golden-{stem}"));
    let report = work.join(format!("golden-{stem}.txt"));
    let mut command = toolchain.jaic_command();

    command
        .arg(source)
        .args(&quiet)
        .args(&toolchain.flags)
        .args(root_flags)
        .args(toolchain.deps_args(Program::File(source), root_flags, false)?)
        .arg("-exe")
        .arg(&exe)
        .env(jacket_config::env::REPORT_EXE.name, &report)
        .current_dir(work);

    if toolchain.coverage {
        command.arg("-coverage");
    }

    // A program that builds and runs others at compile time reports what they ran too.
    if let Some(dir) = &toolchain.coverage_dir {
        command.env(jacket_config::env::COVERAGE_DIR.name, dir);
    }

    let output = command
        .output_one_start()
        .map_err(|error| format!("could not start `{}`: {error}", toolchain.jaic.display()))?;

    if !output.status.success() {
        let text = compile_output(&output);

        // A program without `main` that does its work at compile time: it only has to
        // type-check, and what the compiler printed is its output.
        if text.contains("has no `main` procedure") || text.contains("no exported 'main'") {
            let checked = toolchain
                .jaic_command()
                .arg(source)
                .args(&quiet)
                .args(&toolchain.flags)
                .args(root_flags)
                .arg("-check")
                .current_dir(work)
                .output_one_start()
                .map_err(|error| {
                    format!("could not start `{}`: {error}", toolchain.jaic.display())
                })?;

            if checked.status.success() {
                return Ok(Built {
                    exe: Some(exe.clone()),
                    invocation: Invocation {
                        program: exe.clone(),
                        args: Vec::new(),
                        cwd: cwd.to_path_buf(),
                        ..Invocation::default()
                    },
                    stdout: checked.stdout,
                    stderr: checked.stderr,
                    compile_time_only: true,
                });
            }

            return Err(format!(
                "it does not type-check:\n{}",
                compile_output(&checked)
            ));
        }

        return Err(format!("it does not compile:\n{text}"));
    }

    let exe = std::fs::read_to_string(&report)
        .ok()
        .and_then(|t| t.lines().last().map(PathBuf::from))
        .filter(|p| p.is_file())
        .unwrap_or(exe);
    let compile_time_only = !exe.is_file();

    if !compile_time_only && toolchain.runner.is_empty() {
        stage_dlls(&exe)?;
    }

    let (program, args) = program_and_args(&exe, &toolchain.runner, &[]);
    let env = coverage_env(toolchain);

    Ok(Built {
        exe: Some(exe),
        invocation: Invocation {
            program,
            args,
            cwd: cwd.to_path_buf(),
            env,
            ..Invocation::default()
        },
        stdout: output.stdout,
        stderr: output.stderr,
        compile_time_only,
    })
}

/// Runs `invocation` with no records expected: everything it prints is its output.
/// Its supplied timeout covers the whole process from launch, without a Testing start record.
pub(super) fn run_plain(
    invocation: &Invocation,
    timeout: Option<Duration>,
    live: &mut dyn FnMut(Live),
) -> exec::Outcome {
    let limit = |_: &str| None;
    let limits = Limits {
        process_timeout: timeout,
        timeout: &limit,
        slow: None,
        stream: false,
    };

    exec::run(invocation, &limits, live)
}

/// Type-checks the golden test `source` (`check_only`): it must pass.
fn check_only(source: &Path, root_flags: &[String], toolchain: &Toolchain, cwd: &Path) -> Checked {
    let mut checked = Checked::default();
    let output = toolchain
        .jaic_command()
        .arg(source)
        .arg("-check")
        .arg("-quiet")
        .args(&toolchain.flags)
        .args(root_flags)
        .args(
            match toolchain.deps_args(Program::File(source), root_flags, false) {
                Ok(args) => args,
                Err(error) => {
                    checked.problems.push(error);
                    return checked;
                }
            },
        )
        .current_dir(cwd)
        .output_one_start();

    match output {
        Ok(output) if output.status.success() => {}
        Ok(output) => checked.problems.push(format!(
            "it does not type-check:\n{}",
            compile_output(&output)
        )),
        Err(error) => checked.problems.push(format!(
            "could not start `{}`: {error}",
            toolchain.jaic.display()
        )),
    }

    checked.passed = checked.problems.is_empty();
    checked
}

/// The program's arguments: `$TEMP` is a fresh folder, `$DIR` the test's folder (for fixture
/// files beside it) and `${NAME}` the environment variable `NAME`, which must be set: a test
/// that needs a file the machine provides (a font) fails, instead of running without it.
fn expand_args(
    args: &[String],
    temp: &str,
    dir: &str,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<Vec<String>, String> {
    let mut expanded = Vec::new();

    for arg in args {
        let text = arg.replace("$TEMP", temp).replace("$DIR", dir);
        let mut rest = text.as_str();
        let mut done = String::new();

        // A value is not read again, so one that holds `${` stays as it is.
        while let Some(start) = rest.find("${") {
            let Some(length) = rest[start..].find('}') else {
                return Err(format!(
                    "the argument `{arg}` has `${{` without a closing `}}`"
                ));
            };
            let name = &rest[start + 2..start + length];
            let Some(value) = env(name).filter(|v| !v.is_empty()) else {
                return Err(format!(
                    "the argument `{arg}` needs the environment variable {name}, which is not set"
                ));
            };

            done.push_str(&rest[..start]);
            done.push_str(&value);
            rest = &rest[start + length + 1..];
        }

        done.push_str(rest);
        expanded.push(done);
    }

    Ok(expanded)
}

/// Whether the golden program `source` can be built together with the others of its root: it
/// has a `main` and reads nothing a shared program would change (its own arguments, the build
/// options, the context), and the compiler is not asked for its warnings.
pub(super) fn shareable(source: &Path, options: &TestOptions) -> bool {
    if !options.args.is_empty() || options.warns.is_some() {
        return false;
    }

    let Ok(text) = std::fs::read_to_string(source) else {
        return false;
    };

    super::doctest::has_main(&text)
        && !["#import \"Compiler\"", "#add_context", "command_line"]
            .iter()
            .any(|word| text.contains(word))
}

/// The groups the golden programs `cases` (their case index, file and options) of one root build
/// in, with their sources under `work`.
pub(super) fn tasks(
    cases: &[(usize, PathBuf, &TestOptions)],
    toolchain: &Toolchain,
    work: &Path,
) -> Vec<Task> {
    if toolchain.interp || toolchain.coverage || toolchain.coverage_dir.is_some() {
        return Vec::new();
    }

    // A program run through a runner or on wasm cannot be told its case by the environment.
    let runs_here = toolchain.os != "wasm" && toolchain.runner.is_empty();

    let mut tasks = Vec::new();

    for kind in [Group::Run, Group::Check] {
        if kind == Group::Run && !runs_here {
            continue;
        }

        let members: Vec<&(usize, PathBuf, &TestOptions)> = cases
            .iter()
            .filter(|(_, file, options)| {
                let checks = toolchain.check_only || options.check_only;

                (kind == Group::Check) == checks && shareable_in(file, options, checks)
            })
            .collect();

        for (n, chunk) in members.chunks(super::shared::CHUNK).enumerate() {
            tasks.push(Task {
                units: chunk
                    .iter()
                    .map(|(index, file, _)| {
                        let file = std::path::absolute(file).unwrap_or_else(|_| file.clone());
                        let text = path_text(&file);

                        Unit {
                            index: *index,
                            marks: vec![
                                format!("{text}:"),
                                format!("{}:", jacket_config::to_slash(&text)),
                            ],
                            import: file,
                        }
                    })
                    .collect(),
                flavor: Flavor::Golden,
                kind,
                dir: work.join(format!(
                    "golden-{}-{n}",
                    if kind == Group::Run {
                        "run"
                    } else {
                        "check"
                    }
                )),
            });
        }
    }

    tasks
}

/// `shareable`, where only type-checking (`checks`) lets a program keep its arguments.
fn shareable_in(source: &Path, options: &TestOptions, checks: bool) -> bool {
    shareable(
        source,
        &TestOptions {
            args: if checks {
                Vec::new()
            } else {
                options.args.clone()
            },
            warns: if checks {
                None
            } else {
                options.warns.clone()
            },
            ..options.clone()
        },
    )
}

/// Builds and runs the golden test `source`; `options` set its arguments and the warning it
/// must produce. `shared` has the case built with others, when it was.
#[allow(clippy::too_many_arguments)]
pub(super) fn golden(
    (source, index): (&Path, usize),
    shared: &Shared,
    options: &TestOptions,
    root_flags: &[String],
    toolchain: &Toolchain,
    (work, cwd): (&Path, &Path),
    timeout: Option<Duration>,
    accept: bool,
    live: &mut dyn FnMut(Live),
) -> Checked {
    if shared.is_checked(index) {
        return Checked {
            passed: true,
            ..Checked::default()
        };
    }

    if options.check_only || toolchain.check_only {
        return check_only(source, root_flags, toolchain, cwd);
    }

    let mut checked = Checked::default();
    let Built {
        exe: _,
        mut invocation,
        stdout: build_stdout,
        stderr: build_stderr,
        compile_time_only,
    } = match shared.invocation(
        index,
        toolchain,
        cwd,
        Some(&format!("golden-{}", file_name(&source.with_extension("")))),
    ) {
        Some(invocation) => Built {
            exe: None,
            invocation,
            stdout: Vec::new(),
            stderr: Vec::new(),
            compile_time_only: false,
        },
        None => match built(
            source,
            root_flags,
            toolchain,
            work,
            cwd,
            options.warns.is_none(),
        ) {
            Ok(built) => built,
            Err(problem) => {
                checked.problems.push(problem);
                return checked;
            }
        },
    };
    let build_output = format!(
        "{}{}",
        String::from_utf8_lossy(&build_stderr),
        String::from_utf8_lossy(&build_stdout)
    );

    if !options.args.is_empty() {
        let temp = work.join("temp");
        let _ = std::fs::create_dir_all(&temp);
        let temp = temp.to_string_lossy().into_owned();
        let dir = source.parent().unwrap_or(Path::new("."));
        let dir = std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf());
        let args = match expand_args(
            &options.args,
            &temp,
            &dir.to_string_lossy(),
            &jacket_config::env::for_program,
        ) {
            Ok(args) => args,
            Err(problem) => {
                checked.problems.push(problem);
                return checked;
            }
        };

        if toolchain.interp {
            invocation.args.push("--".into());
        }

        invocation.args.extend(args);
    }

    let outcome = if compile_time_only {
        exec::Outcome {
            ending: Ending::Exited(0),
            preamble_stdout: build_stdout,
            preamble: build_stderr,
            tests: Vec::new(),
            missing: Vec::new(),
        }
    } else {
        run_plain(&invocation, timeout, live)
    };

    checked.stdout = outcome.preamble_stdout;
    checked.stderr = outcome.preamble;

    if outcome.ending == Ending::TimedOut {
        checked.timed_out = true;
        checked.problems.push("it timed out".into());

        return checked;
    }

    checked.crashed = outcome.ending.crashed();
    let code = match outcome.ending {
        Ending::Exited(code) => Some(code),
        _ => None,
    };
    let expected = match expectations(source) {
        Ok(expected) => expected,
        Err(problem) => {
            checked.problems.push(problem);
            return checked;
        }
    };
    let want_code = expected.exit().unwrap_or(0);

    // A program a signal ended has no status to accept.
    if accept && expected.exit().is_some() && code.is_some() {
        if let Some(code) = code
            && code != want_code
        {
            match rewrite(source, |found| found.set_exit(code)) {
                Ok(()) => checked.accept(source),
                Err(problem) => checked.problems.push(problem),
            }
        }
    } else if code != Some(want_code) {
        checked.problems.push(format!(
            "the program {}, want status {want_code}",
            ending_text(&outcome.ending)
        ));
    }

    if compares_stream(!expected.outputs(Stream::Stdout).is_empty(), accept, false) {
        expect_text(
            source,
            Stream::Stdout,
            &normalized(&checked.stdout),
            "standard output",
            accept,
            &mut checked,
        );
    }

    if let Some(warning) = &options.warns {
        let seen = format!("{build_output}{}", normalized(&checked.stderr));

        if !seen.contains(warning.as_str()) {
            checked.problems.push(format!(
                "no warning contains `{warning}`; the compiler said:\n{seen}"
            ));
        }
    }

    if compares_stream(
        !expected.outputs(Stream::Stderr).is_empty(),
        accept,
        checked.crashed,
    ) {
        expect_text(
            source,
            Stream::Stderr,
            &normalized(&checked.stderr),
            "standard error",
            accept,
            &mut checked,
        );
    }

    checked.passed = checked.problems.is_empty();
    checked
}

/// `text` with `dir` written `$DIR`, `stdlib` (and the compiler's `<stdlib>`) `$STDLIB`, `project`
/// (the folder with `jacket.toml`) `$ROOT` and the `imports` folders `$IMPORT1`, `$IMPORT2`, ... in the order given,
/// separators as `/`. Paths outside all of them stay as printed. A location in a library source
/// (a `.jai` file under `$STDLIB` or `$IMPORTn`) loses its line and column, which change with the library.
pub(super) fn normalize_paths(
    text: &str,
    dir: &Path,
    stdlib: &Path,
    project: &Path,
    imports: &[PathBuf],
) -> String {
    // `jaic` names files of the library `jacket test` gave it `<stdlib>/...`.
    let mut text = text.replace("\r\n", "\n").replace("<stdlib>/", "$STDLIB/");
    let imports: Vec<(&Path, String)> = imports
        .iter()
        .enumerate()
        .filter(|(_, path)| path.is_absolute())
        .map(|(i, path)| (path.as_path(), format!("$IMPORT{}", i + 1)))
        .collect();
    let named = [(stdlib, "$STDLIB"), (dir, "$DIR"), (project, "$ROOT")]
        .into_iter()
        .map(|(path, name)| (path, name.to_string()))
        .chain(imports);

    for (path, name) in named {
        let name = name.as_str();
        // The compiler prints resolved paths, so `a/../stdlib` must match its canonical form too.
        let real = jaic::canonicalize(path).ok();

        for path in [Some(path), real.as_deref()].into_iter().flatten() {
            let plain = path.to_string_lossy().into_owned();
            let plain = plain.strip_prefix(r"\\?\").unwrap_or(&plain).to_string();
            let forward = jacket_config::to_slash(&plain);

            for form in [plain, forward] {
                if !form.is_empty() {
                    text = replace_path(&text, &form, name);
                }
            }
        }
    }

    // Paths after `$DIR`, `$STDLIB` and `$ROOT` keep their own separators on Windows; make them alike.
    text.lines()
        .map(|line| {
            if ["$DIR\\", "$STDLIB\\", "$ROOT\\", "$IMPORT"]
                .iter()
                .any(|p| line.contains(p))
            {
                return jacket_config::to_slash(line);
            }

            // A relative location such as `..\..\layout.jai:67:13:` gets `/` in its path only.
            match location_end(line) {
                Some(end) if line[..end].contains('\\') => {
                    format!("{}{}", jacket_config::to_slash(&line[..end]), &line[end..])
                }
                _ => match frame_path(line) {
                    Some((start, end)) => format!(
                        "{}{}{}",
                        &line[..start],
                        jacket_config::to_slash(&line[start..end]),
                        &line[end..]
                    ),
                    None => line.to_string(),
                },
            }
        })
        .map(super::library_location::without_lines)
        .collect::<Vec<_>>()
        .join("\n")
        + if text.ends_with('\n') {
            "\n"
        } else {
            ""
        }
}

/// `text` with each whole-path occurrence of `path` replaced by `name`: `/s` is not found in
/// `/src`, only where a path ends (a separator, the end, or punctuation) and starts (not inside a
/// longer name).
fn replace_path(text: &str, path: &str, name: &str) -> String {
    let name_char = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.');
    let mut out = String::with_capacity(text.len());
    let mut last = 0;

    for (at, _) in text.match_indices(path) {
        let whole = !text[..at].chars().next_back().is_some_and(name_char)
            && !text[at + path.len()..]
                .chars()
                .next()
                .is_some_and(name_char);

        if whole && at >= last {
            out.push_str(&text[last..at]);
            out.push_str(name);
            last = at + path.len();
        }
    }

    out.push_str(&text[last..]);
    out
}

/// Where the path of the location starting `line` ends (`path:line:`): the first `:` followed by a
/// digit, with no space before it. `None` when the line does not start with a location.
fn location_end(line: &str) -> Option<usize> {
    let end = line
        .char_indices()
        .find(|&(i, c)| c == ':' && line[i + 1..].starts_with(|d: char| d.is_ascii_digit()))?
        .0;
    (end > 0 && !line[..end].contains(' ')).then_some(end)
}

/// The path of a call stack frame (`    `name` at path:line`) as the byte range in `line`; `None` when
/// the line is not a frame.
fn frame_path(line: &str) -> Option<(usize, usize)> {
    if !line.starts_with("    `") {
        return None;
    }

    let start = line.find("` at ")? + "` at ".len();
    let end = start + line[start..].rfind(':')?;

    line[end + 1..]
        .chars()
        .all(|c| c.is_ascii_digit())
        .then_some((start, end))
}

/// The folders compile-fail output names as `$STDLIB` and `$ROOT`.
pub(super) struct Folders<'a> {
    pub stdlib: &'a Path,
    pub project: &'a Path,
}

/// The command that type-checks the compile-fail test `source` from `dir`. Its diagnostics are
/// compared with text written once, so their layout and colours are fixed here and do not follow
/// the environment of whoever runs the tests (`JAIC_DIAGNOSTICS`, `LANG`, a terminal).
fn compile_fail_command(
    source: &Path,
    root_flags: &[String],
    toolchain: &Toolchain,
    dir: &Path,
) -> std::process::Command {
    let mut command = toolchain.jaic_command();

    command
        .arg(source)
        .arg("-check")
        .arg("-quiet")
        .arg("-no_color")
        .args(&toolchain.flags)
        .args(root_flags)
        .env("NO_COLOR", "1")
        .env(jacket_config::env::DIAGNOSTICS.name, "plain")
        .current_dir(dir);
    command
}

/// Type-checks the compile-fail test `source`: it must fail, printing its expected diagnostics (or, with
/// `compile_fail(text)`, diagnostics that contain the text). Missing expected diagnostics are written from
/// what the compiler printed when `create_missing` (`--create-missing`), else it fails.
pub(super) fn compile_fail(
    source: &Path,
    options: &TestOptions,
    root_flags: &[String],
    toolchain: &Toolchain,
    folders: &Folders,
    accept: bool,
    create_missing: bool,
) -> Checked {
    // From the test's folder, diagnostics name the file without a path.
    let dir = source.parent().unwrap_or(Path::new("."));
    let mut checked = Checked::default();
    let output = compile_fail_command(source, root_flags, toolchain, dir).output_one_start();
    let output = match output {
        Ok(output) => output,
        Err(error) => {
            checked.problems.push(format!(
                "could not start `{}`: {error}",
                toolchain.jaic.display()
            ));
            return checked;
        }
    };

    if output.status.success() {
        checked
            .problems
            .push("it compiled; a compile-fail test must not".into());
        return checked;
    }

    // The import folders the build named (`-import_dir`), each written `$IMPORTn`.
    let flags: Vec<String> = toolchain.flags.iter().chain(root_flags).cloned().collect();
    let imports = jaic_cli_args::arguments::import_dirs(&flags);
    let got = normalize_paths(
        &compile_output(&output),
        dir,
        folders.stdlib,
        folders.project,
        &imports,
    );
    let found = match expectations(source) {
        Ok(found) => found,
        Err(problem) => {
            checked.problems.push(problem);
            return checked;
        }
    };
    let has_diagnostics = !found.outputs(Stream::Stderr).is_empty();

    if let Some(part) = &options.diagnostic_contains {
        if !got.contains(part.as_str()) {
            checked
                .problems
                .push(format!("the diagnostics do not contain `{part}`:\n{got}"));
        }
    } else if has_diagnostics || accept {
        expect_text(
            source,
            Stream::Stderr,
            &got,
            "the diagnostic output",
            accept,
            &mut checked,
        );
    } else if create_missing {
        match rewrite(source, |found| found.set_output(Stream::Stderr, &got)) {
            Ok(()) => checked.created.push(source.to_path_buf()),
            Err(problem) => checked.problems.push(problem),
        }
    } else {
        checked.problems.push(format!(
            "{} has no expected diagnostics; `jacket test --create-missing` writes them from these diagnostics:\n{got}",
            file_name(source)
        ));
    }

    checked.passed = checked.problems.is_empty();
    checked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_variable_holding_its_own_name_is_inserted_once() {
        let env = |_: &str| Some("${X}".to_string());
        let expanded = expand_args(&["a-${X}-${Y}".into()], "t", "d", &env).unwrap();

        assert_eq!(expanded, ["a-${X}-${X}"]);
    }

    #[test]
    fn a_compile_fail_test_checks_with_the_plain_layout_whatever_the_environment_says() {
        let dir = test_support::TempDir::new("golden-layout");
        let jaic = dir.join("jaic");

        std::fs::write(&jaic, "compiler").unwrap();
        let toolchain = Toolchain {
            deps: std::sync::Arc::new(
                super::super::deps_store::Store::at(dir.join("store"), &jaic).unwrap(),
            ),
            jaic,
            stdlib: PathBuf::from("/stdlib"),
            flags: Vec::new(),
            interp: false,
            runner: Vec::new(),
            os: "linux".into(),
            coverage: false,
            coverage_dir: None,
            check_only: false,
            environment_flags: 0,
        };
        let command = compile_fail_command(Path::new("bad.jai"), &[], &toolchain, &dir);
        let env = |name: &str| {
            command
                .get_envs()
                .find(|(key, _)| *key == name)
                .and_then(|(_, value)| value)
                .map(|value| value.to_string_lossy().into_owned())
        };

        assert_eq!(env("JAIC_DIAGNOSTICS").as_deref(), Some("plain"));
        assert_eq!(env("NO_COLOR").as_deref(), Some("1"));
    }

    #[test]
    fn paths_become_placeholders() {
        let text = "/r/tests/compile_fail/bad.jai:3:1: error: x\n/s/Basic/module.jai:9: note\n";

        assert_eq!(
            normalize_paths(
                text,
                Path::new("/r/tests/compile_fail"),
                Path::new("/s"),
                Path::new("/r"),
                &[]
            ),
            "$DIR/bad.jai:3:1: error: x\n$STDLIB/Basic/module.jai: note\n"
        );
        assert_eq!(
            normalize_paths(
                "C:\\r\\t\\bad.jai:1: e\r\n",
                Path::new("C:\\r\\t"),
                Path::new("C:\\s"),
                Path::new("C:\\r"),
                &[]
            ),
            "$DIR/bad.jai:1: e\n"
        );
        assert_eq!(
            normalize_paths(
                "..\\..\\layout.jai:67:13: error: a\\b\n",
                Path::new("C:\\r\\t"),
                Path::new("C:\\s"),
                Path::new("C:\\r"),
                &[]
            ),
            "../../layout.jai:67:13: error: a\\b\n"
        );
        // Any file a location names, not only Jai sources (a metaprogram reports on its inputs).
        assert_eq!(
            normalize_paths(
                "..\\fixtures/clash.proto:3:15: error: a\\b\nnote: C:\\x 1:2\n",
                Path::new("C:\\r\\t"),
                Path::new("C:\\s"),
                Path::new("C:\\r"),
                &[]
            ),
            "../fixtures/clash.proto:3:15: error: a\\b\nnote: C:\\x 1:2\n"
        );
    }

    #[test]
    fn call_stack_frames_name_their_file_with_forward_slashes() {
        let text = "note: call stack (innermost first):\n    `at` at ..\\..\\a.jai:186\n    `b` at C:\\x\\c.jai:7\n    `c: a\\b` text\n";

        assert_eq!(
            normalize_paths(
                text,
                Path::new("C:\\r\\t"),
                Path::new("C:\\s"),
                Path::new("C:\\r"),
                &[]
            ),
            "note: call stack (innermost first):\n    `at` at ../../a.jai:186\n    `b` at C:/x/c.jai:7\n    `c: a\\b` text\n"
        );
    }

    #[test]
    fn project_files_outside_the_test_folder_are_relative_to_root() {
        let dir = Path::new("/r/tests/compile_fail");
        let text = "/r/src/lib.jai:4:2: error: x\n/r/tests/other/a.jai:1:1: note\n/r/tests/compile_fail/bad.jai:3:1: e\n/s/Basic/module.jai:9: note\n/elsewhere/f.jai:1:1: e\n";

        assert_eq!(
            normalize_paths(text, dir, Path::new("/s"), Path::new("/r"), &[]),
            "$ROOT/src/lib.jai:4:2: error: x\n$ROOT/tests/other/a.jai:1:1: note\n$DIR/bad.jai:3:1: e\n$STDLIB/Basic/module.jai: note\n/elsewhere/f.jai:1:1: e\n"
        );
        // The stdlib inside the project stays `$STDLIB`, and `\` after `$ROOT` becomes `/`.
        assert_eq!(
            normalize_paths(
                "C:\\r\\stdlib\\B\\m.jai:1: e\nC:\\r\\src\\lib.jai:2: e\n",
                Path::new("C:\\r\\t"),
                Path::new("C:\\r\\stdlib"),
                Path::new("C:\\r"),
                &[]
            ),
            "$STDLIB/B/m.jai: e\n$ROOT/src/lib.jai:2: e\n"
        );
    }

    #[test]
    fn the_compilers_short_library_path_is_stdlib_too() {
        // `jaic` names library files `<stdlib>/...`, the library `jacket test` gives it.
        let text = "<stdlib>/Basic/scalar.jai:129:10: note: x\n/s/Basic/module.jai:9: note\n";

        assert_eq!(
            normalize_paths(
                text,
                Path::new("/r/t"),
                Path::new("/s"),
                Path::new("/r"),
                &[]
            ),
            "$STDLIB/Basic/scalar.jai: note: x\n$STDLIB/Basic/module.jai: note\n"
        );
    }

    #[test]
    fn import_folders_are_numbered_in_flag_order() {
        // A path needs a drive to be absolute on Windows, which the import folders must be.
        let libs = if cfg!(windows) {
            "C:/libs"
        } else {
            "/libs"
        };
        let dir = Path::new("/r/tests/compile_fail");
        let imports = [
            PathBuf::from(format!("{libs}/a")),
            PathBuf::from(format!("{libs}/b")),
        ];
        let text = format!(
            "{libs}/b/x.jai:1:1: error: x\n{libs}/a/y/z.jai:2:2: note\n{libs}/ab/q.jai:3:3: e\n"
        );

        assert_eq!(
            normalize_paths(&text, dir, Path::new("/s"), Path::new("/r"), &imports),
            format!("$IMPORT2/x.jai: error: x\n$IMPORT1/y/z.jai: note\n{libs}/ab/q.jai:3:3: e\n")
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_library_is_found_by_any_spelling_of_its_path() {
        let base = std::env::temp_dir().join(format!("jacket-norm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let real = base.join("real/stdlib");

        std::fs::create_dir_all(real.join("Basic")).unwrap();
        std::fs::create_dir_all(base.join("real/case")).unwrap();
        std::os::unix::fs::symlink(base.join("real"), base.join("link")).unwrap();
        let canonical = real.canonicalize().unwrap();
        let dir = base.join("real/case").canonicalize().unwrap();
        let printed = format!("{}/Basic/module.jai:9: note\n", canonical.display());
        let want = "$STDLIB/Basic/module.jai: note\n";
        // The library as given: canonical, through a symlink, or with a `..`; and the compiler
        // printing the symlink's spelling for a library named through it.
        let linked = base.join("link/stdlib");
        let dotted = base.join("real/case/../stdlib");

        for stdlib in [&canonical, &linked, &dotted] {
            assert_eq!(normalize_paths(&printed, &dir, stdlib, &base, &[]), want);
        }

        let through_link = format!("{}/Basic/module.jai:9: note\n", linked.display());

        assert_eq!(
            normalize_paths(&through_link, &dir, &linked, &base, &[]),
            want
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn arguments_expand_folders_and_environment_variables() {
        let env = |name: &str| (name == "FONT").then(|| "/fonts/a.ttf".to_string());
        let args = [
            "$TEMP/data".to_string(),
            "$DIR/x.bmp".into(),
            "${FONT}".into(),
        ];

        assert_eq!(
            expand_args(&args, "/t", "/d", &env).unwrap(),
            ["/t/data", "/d/x.bmp", "/fonts/a.ttf"]
        );
        let missing = expand_args(&["${NOPE}".to_string()], "/t", "/d", &env).unwrap_err();

        assert!(missing.contains("NOPE"), "{missing}");
        assert!(expand_args(&["${NOPE".to_string()], "/t", "/d", &env).is_err());
    }

    #[test]
    fn accepting_creates_no_golden_and_keeps_a_crash_stderr() {
        assert!(!compares_stream(false, true, false));
        assert!(!compares_stream(false, false, false));
        assert!(compares_stream(true, true, false));
        assert!(compares_stream(true, false, true));
        assert!(!compares_stream(true, true, true));
    }

    fn scratch(name: &str, text: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("jacket-{name}-{}", std::process::id()));

        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("t.jai");

        std::fs::write(&source, text).unwrap();
        (dir, source)
    }

    #[test]
    fn any_alternative_output_passes() {
        let (dir, source) = scratch(
            "alt",
            "main :: () {}\n\n//= stdout\n//| opened\n//= stdout\n//| unavailable\n",
        );

        for (got, passes) in [
            ("opened\n", true),
            ("unavailable\n", true),
            ("other\n", false),
        ] {
            let mut checked = Checked::default();

            expect_text(
                &source,
                Stream::Stdout,
                got,
                "standard output",
                false,
                &mut checked,
            );
            assert_eq!(checked.problems.is_empty(), passes, "{got}");
        }

        // Accepting keeps the outputs that exist and adds nothing for them.
        let mut checked = Checked::default();
        let before = std::fs::read_to_string(&source).unwrap();

        expect_text(
            &source,
            Stream::Stdout,
            "unavailable\n",
            "standard output",
            true,
            &mut checked,
        );
        assert!(checked.accepted.is_empty());
        assert_eq!(std::fs::read_to_string(&source).unwrap(), before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_golden_that_cannot_be_rewritten_is_a_problem() {
        let mut checked = Checked::default();

        // It reads, and nobody, root included, can write it.
        expect_text(
            Path::new("/proc/version"),
            Stream::Stdout,
            "changed\n",
            "standard output",
            true,
            &mut checked,
        );
        assert!(checked.accepted.is_empty());
        assert!(!checked.problems.is_empty(), "the run passed");
    }

    #[test]
    fn accepting_rewrites_the_block_in_place() {
        let (dir, source) = scratch(
            "accept",
            "main :: () {}\n\n//= stdout\n//| one\n//| two\n//= exit 0\n",
        );
        let mut checked = Checked::default();

        // A passing golden is left as it is.
        expect_text(
            &source,
            Stream::Stdout,
            "one\ntwo\n",
            "standard output",
            true,
            &mut checked,
        );
        assert!(checked.accepted.is_empty());

        expect_text(
            &source,
            Stream::Stdout,
            "changed\n",
            "standard output",
            true,
            &mut checked,
        );
        rewrite(&source, |found| found.set_exit(2)).unwrap();
        assert_eq!(checked.accepted, std::slice::from_ref(&source));
        assert_eq!(
            std::fs::read_to_string(&source).unwrap(),
            "main :: () {}\n\n//= stdout\n//| changed\n//= exit 2\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_block_that_does_not_read_fails_the_test() {
        let (dir, source) = scratch("broken", "main :: () {}\n\n//= stdot\n");
        let mut checked = Checked::default();

        expect_text(
            &source,
            Stream::Stdout,
            "x\n",
            "standard output",
            false,
            &mut checked,
        );
        assert_eq!(checked.problems.len(), 1);
        assert!(
            checked.problems[0].contains("stdot"),
            "{:?}",
            checked.problems
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
