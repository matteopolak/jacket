//! Build outputs a checkout needs before some tests can run. A fresh checkout (a git worktree
//! above all) has none of them, and each missing one fails every test that uses it with a link
//! error or a failed `file_open`; this names them once, with the command that builds each.
//!
//! The ones the checkout can build itself, the fixture and conformance data and the Debug helper,
//! are also built before the run, when a selected test needs one that is missing ([`prepare`]).
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use jacket_config::TestSetup;
use jaic_toolchain::package::Need;

use super::exec::OutputOneStart;
use super::options::TestOptions;
use super::{Outcome, Status};

/// The directory the repository's tools write to and the tests read from: `target/` of the
/// checkout `root`, or `JACKET_OUTPUT_DIR`.
fn output_dir(root: &Path) -> PathBuf {
    output_override(root).unwrap_or_else(|| root.join("target"))
}

/// `JACKET_OUTPUT_DIR` below the checkout `root` ([`jacket_config::env::output_dir_below`]).
pub(super) fn output_override(root: &Path) -> Option<PathBuf> {
    jacket_config::env::output_dir_below(root, jacket_config::env::OUTPUT_DIR.os())
}

/// Whether `output` exists and was written after `script` last changed. A script whose time cannot
/// be read does not make the output stale.
fn is_newer_than(output: &Path, script: &Path) -> bool {
    let Ok(written) = std::fs::metadata(output).and_then(|m| m.modified()) else {
        return false;
    };

    std::fs::metadata(script)
        .and_then(|m| m.modified())
        .map_or(true, |changed| written >= changed)
}

/// `source` with its comments dropped, as jaic's lexer finds them (block comments nest, and a
/// `//` inside a string is not one).
fn without_comments(source: &str) -> String {
    let (_, comments, _) = jaic::lexer::lex_with_trivia(jaic::source::FileId(0), source);
    let mut out = String::with_capacity(source.len());
    let mut at = 0;

    for comment in comments {
        out.push_str(&source[at..comment.span.start as usize]);
        out.push(' ');
        at = comment.span.end as usize;
    }

    out.push_str(&source[at..]);
    out
}

/// Whether every output of `setup` is there, below the output directory `output` or the project
/// `root`, and, for generated data, no older than its script: a script that changed is run again.
fn built(setup: &TestSetup, root: &Path, output: &Path) -> bool {
    let in_project = setup.root.as_deref() == Some("project");
    let base = if in_project {
        root
    } else {
        output
    };

    !setup.every_run
        && setup.outputs.iter().all(|file| {
            if let Some(prefix) = file.strip_suffix('*') {
                let path = base.join(prefix);
                let (Some(folder), Some(stem)) = (path.parent(), path.file_name()) else {
                    return false;
                };

                std::fs::read_dir(folder).is_ok_and(|entries| {
                    entries.flatten().any(|e| {
                        e.file_name()
                            .to_string_lossy()
                            .starts_with(&*stem.to_string_lossy())
                    })
                })
            } else {
                let path = base.join(file);

                if in_project {
                    path.exists()
                } else {
                    is_newer_than(&path, &root.join(&setup.run))
                }
            }
        })
}

/// Whether the test `file`, whose code without comments ([`without_comments`]) is `code`, reads
/// what `setup` makes. A doc example that spells a fixture path reads no data.
fn needed_by(setup: &TestSetup, file: &Path, code: &str, stdlib: &Path) -> bool {
    setup.mentions.iter().any(|m| code.contains(m))
        || setup
            .below
            .as_ref()
            .is_some_and(|dir| file.starts_with(stdlib.join(dir)))
}

/// What the setups of a project need to know about a run: the setups, where its outputs are, and
/// the test sources, each read and stripped of comments once however many setups and phases ask.
pub(super) struct Prerequisites {
    setups: Vec<TestSetup>,
    /// The folder with `jacket.toml`.
    project: PathBuf,
    stdlib: PathBuf,
    /// The code of each test file read so far, without comments.
    code: BTreeMap<PathBuf, String>,
    /// The setups that failed under `--allow-missing-prerequisites`, each with the reason the
    /// tests that need it are skipped. They are not run again.
    failed: Vec<(TestSetup, String)>,
}

impl Prerequisites {
    pub(super) fn new(setups: &[TestSetup], project: &Path, stdlib: &Path) -> Prerequisites {
        Prerequisites {
            setups: setups.to_vec(),
            project: project.to_path_buf(),
            stdlib: stdlib.to_path_buf(),
            code: BTreeMap::new(),
            failed: Vec::new(),
        }
    }

    /// The code of `files` that is not known yet, read once. A file that cannot be read is an
    /// error naming it: assuming it needs nothing would fail later, less clearly.
    fn read(&mut self, files: &[PathBuf]) -> Result<(), String> {
        for file in files {
            if self.code.contains_key(file) {
                continue;
            }

            let source = std::fs::read_to_string(file).map_err(|error| {
                format!(
                    "cannot read the test `{}` to find what it needs: {}",
                    file.display(),
                    jaic::io_reason(&error)
                )
            })?;

            self.code.insert(file.clone(), without_comments(&source));
        }

        Ok(())
    }

    /// The setups the `files` need whose outputs are missing, in the output directory `output`
    /// (or in the project).
    fn needed(
        &mut self,
        files: &[PathBuf],
        output: &Path,
        early: bool,
    ) -> Result<Vec<TestSetup>, String> {
        let root = self.project.clone();

        self.needed_where(files, early, |setup| !built(setup, &root, output))
    }

    /// The setups the `files` need that are `wanted`: those whose outputs are missing, or those
    /// whose outputs are there to be checked. Nothing for a setup whose script is not in the project, as in a
    /// package without the build scripts.
    fn needed_where(
        &mut self,
        files: &[PathBuf],
        early: bool,
        wanted: impl Fn(&TestSetup) -> bool,
    ) -> Result<Vec<TestSetup>, String> {
        let pending: Vec<usize> = (0..self.setups.len())
            .filter(|&i| {
                let setup = &self.setups[i];

                (!early || setup.before_build)
                    && !self.failed.iter().any(|(done, _)| done.name == setup.name)
                    && self.project.join(&setup.run).is_file()
                    && wanted(setup)
            })
            .collect();

        if pending.is_empty() {
            return Ok(Vec::new());
        }

        self.read(files)?;

        Ok(pending
            .into_iter()
            .map(|i| &self.setups[i])
            .filter(|setup| {
                files
                    .iter()
                    .any(|file| needed_by(setup, file, &self.code[file], &self.stdlib))
            })
            .cloned()
            .collect())
    }

    /// Builds the outputs that tests among `files` read and a fresh checkout lacks, once, before
    /// anything runs. It costs a few file checks when they are there. A script that cannot run is
    /// an error that names the command to run by hand: the tests would only fail later, less
    /// clearly.
    ///
    /// With `allow` (`--allow-missing-prerequisites`) a script that fails is not an error: the
    /// tests that need it are skipped ([`Prerequisites::unavailable`]).
    pub(super) fn prepare(&mut self, files: &[PathBuf], allow: bool) -> Result<(), String> {
        self.prepare_with("python3", files, false, allow)
    }

    /// [`Prerequisites::prepare`] for the outputs a test program reads while it compiles, which
    /// must exist before the programs are built.
    pub(super) fn prepare_for_build(
        &mut self,
        files: &[PathBuf],
        allow: bool,
    ) -> Result<(), String> {
        self.prepare_with("python3", files, true, allow)
    }

    /// Why `file` cannot run: it needs a setup that failed under `--allow-missing-prerequisites`.
    pub(super) fn unavailable(&mut self, file: &Path) -> Result<Option<String>, String> {
        if self.failed.is_empty() {
            return Ok(None);
        }

        self.read(std::slice::from_ref(&file.to_path_buf()))?;

        Ok(self
            .failed
            .iter()
            .find(|(setup, _)| needed_by(setup, file, &self.code[file], &self.stdlib))
            .map(|(_, reason)| reason.clone()))
    }

    fn prepare_with(
        &mut self,
        python: &str,
        files: &[PathBuf],
        early: bool,
        allow: bool,
    ) -> Result<(), String> {
        let root = self.project.clone();
        let output = output_dir(&root);
        let mut ran: Vec<(String, Vec<String>)> = Vec::new();
        let missing = self.needed(files, &output, early)?;
        let checked = self.needed_where(files, early, |setup| {
            !setup.check.is_empty() && built(setup, &root, &output)
        })?;

        for setup in missing {
            // One script builds several outputs; a run that was due for two of them is one run.
            let key = (setup.run.clone(), setup.args.clone());

            if ran.contains(&key) {
                continue;
            }

            ran.push(key);
            crate::status::row(
                "building",
                format_args!(
                    "{} ({})",
                    setup.name,
                    if setup.every_run {
                        "for this machine"
                    } else {
                        "first run in this checkout"
                    }
                ),
            );

            if let Err(error) = run_setup(&setup, python, &root, &self.stdlib) {
                self.refuse(&setup, &error, "could not be built", allow)?;
            }
        }

        for setup in checked {
            if let Err(error) = check_setup(&setup, python, &root, &self.stdlib) {
                self.refuse(&setup, &error, "is out of date", allow)?;
            }
        }

        Ok(())
    }

    /// Stops the run with `error` about `setup`, or with `allow` skips the tests that need it,
    /// giving `what` as the reason.
    fn refuse(
        &mut self,
        setup: &TestSetup,
        error: &str,
        what: &str,
        allow: bool,
    ) -> Result<(), String> {
        if !allow {
            return Err(format!(
                "{error}\nnote: or pass --allow-missing-prerequisites to skip the tests that need {}",
                setup.name
            ));
        }

        crate::status::warning(format_args!(
            "{error}\nnote: the tests that need {} are skipped (--allow-missing-prerequisites)",
            setup.name
        ));
        let reason = format!(
            "missing test prerequisite: {} {what} ({})",
            setup.name, setup.run
        );

        // Every setup that runs the same program the same way fails with it.
        for other in self.setups.clone() {
            if other.run == setup.run && other.args == setup.args {
                self.failed.push((other, reason.clone()));
            }
        }

        Ok(())
    }
}

/// The command that builds what `setup` makes, as typed in the project.
fn by_hand(setup: &TestSetup, root: &Path) -> String {
    let envs: String = setup
        .env
        .iter()
        .map(|(name, value)| {
            format!(
                "{name}={} ",
                value.replace("{project}", &root.display().to_string())
            )
        })
        .collect();
    let python = if setup.run.ends_with(".py") {
        "python3 "
    } else {
        ""
    };

    format!("{envs}{python}{} {}", setup.run, setup.args.join(" "))
        .trim_end()
        .to_string()
}

/// Runs the program of `setup` with its `check` arguments.
fn check_setup(setup: &TestSetup, python: &str, root: &Path, stdlib: &Path) -> Result<(), String> {
    let args: Vec<String> = setup.args.iter().chain(&setup.check).cloned().collect();
    let output = start_setup(setup, &args, python, root, stdlib)?;

    if !output.status.success() {
        return Err(format!(
            "{} is out of date: {}\nhelp: run `{}`",
            setup.name,
            String::from_utf8_lossy(&output.stderr).trim(),
            by_hand(setup, root)
        ));
    }

    Ok(())
}

/// Runs the program of `setup` with `args` in the project `root`.
fn start_setup(
    setup: &TestSetup,
    args: &[String],
    python: &str,
    root: &Path,
    stdlib: &Path,
) -> Result<std::process::Output, String> {
    let script = setup.run.ends_with(".py");
    let envs = setup.env.iter().map(|(name, value)| {
        (
            name,
            value.replace("{project}", &root.display().to_string()),
        )
    });
    let mut command = Command::new(if script {
        python.into()
    } else {
        root.join(&setup.run)
    });

    if script {
        command.arg(root.join(&setup.run));
    }

    command
        .args(args)
        .envs(envs)
        .env(jacket_config::env::STDLIB.name, stdlib)
        .current_dir(root)
        .output_one_start()
        .map_err(|error| {
            let reason = if script {
                crate::prerequisite::spawn_error(
                    &error,
                    &jaic_toolchain::package::Need::Python,
                    python,
                    "jacket test",
                )
            } else {
                format!("cannot run `{}`: {error}", setup.run)
            };

            format!(
                "{reason}\nnote: or build {} yourself: {}",
                setup.name,
                by_hand(setup, root)
            )
        })
}

/// Runs the program of `setup` in the project `root`.
fn run_setup(setup: &TestSetup, python: &str, root: &Path, stdlib: &Path) -> Result<(), String> {
    let output = start_setup(setup, &setup.args, python, root, stdlib)?;

    if !output.status.success() {
        return Err(format!(
            "could not build {}: {}\nhelp: run `{}` to see the failure",
            setup.name,
            String::from_utf8_lossy(&output.stderr).trim(),
            by_hand(setup, root)
        ));
    }

    Ok(())
}

/// Why a test that declared `optional(NAME)` is skipped: one of its `args` uses `${NAME}` and
/// the variable is not set. A test that does not declare it runs and fails, on every machine,
/// the way [`super::golden`] fails an argument with an unset variable.
pub(super) fn optional_skip(
    options: &TestOptions,
    env: &dyn Fn(&str) -> Option<String>,
) -> Option<String> {
    options.optional.iter().find_map(|name| {
        let used = options
            .args
            .iter()
            .any(|arg| arg.contains(&format!("${{{name}}}")));

        (used && env(name).is_none_or(|value| value.is_empty()))
            .then(|| format!("missing optional test prerequisite: {name} is not set"))
    })
}

/// With `--allow-missing-prerequisites` (`allow`), a test that failed only because a test-driver
/// probe library is absent is skipped, with the command that builds it. Missing production
/// libraries, assertions, crashes and timeouts stay failures, and without the flag so does this.
pub(super) fn skip_missing_probe(outcome: &mut Outcome, allow: bool) {
    if !allow || outcome.status != Status::Fail || outcome.crashed || !outcome.failures.is_empty() {
        return;
    }

    let text = format!(
        "{}\n{}",
        outcome.problems.join("\n"),
        String::from_utf8_lossy(&outcome.stderr)
    );
    let names = missing_libraries(&text)
        .into_iter()
        .collect::<BTreeSet<_>>();

    if names.is_empty() || names.iter().any(|name| Source::of(name) == Source::Stdlib) {
        return;
    }

    let hints = library_hints(&names);

    outcome.status = Status::Skip;
    outcome.skip_reason = Some(format!("missing test prerequisite: {}", hints.join("; ")));
    outcome.problems.clear();
}

impl Prerequisites {
    /// Build only probes that need system headers and the host C compiler. SDK providers and
    /// the clipboard decoder need separately prepared dependencies and are left to CI's recipes.
    /// The returned directory is added through the compiler API, preserving `JAIC_NATIVE_LIBS`.
    ///
    /// A probe that does not build is an error naming the command and what it printed. With `allow`
    /// (`--allow-missing-prerequisites`) it is a warning, and the tests that link the probe are
    /// skipped ([`skip_missing_probe`]).
    pub(super) fn prepare_probes(
        &mut self,
        files: &[PathBuf],
        allow: bool,
    ) -> Result<Option<PathBuf>, String> {
        if !cfg!(any(target_os = "macos", target_os = "linux")) {
            return Ok(None);
        }

        let stdlib = self.stdlib.clone();

        if !stdlib.join("Compiler/module.jai").is_file() {
            return Ok(None);
        }

        self.read(files)?;

        let output = output_dir(&self.project).join("jacket-test-probes");
        let sources: String = files.iter().map(|file| self.code[file].as_str()).collect();
        let mut probes = vec![(
            "thread_sdk_identity",
            "Thread/tests/sdk-identity.c",
            vec!["-pthread"],
        )];

        if cfg!(target_os = "macos") {
            probes.extend([
                (
                    "unmapping_protection",
                    "Unmapping_Allocator/tests/native/unmapping-protection.c",
                    vec![],
                ),
                (
                    "window_gl_probe",
                    "GL/tests/native/context.m",
                    vec!["-framework", "AppKit", "-framework", "OpenGL"],
                ),
            ]);
        }

        let mut available = false;

        for (name, source, flags) in probes {
            if !sources.contains(name) {
                continue;
            }

            let source = stdlib.join(source);

            if !source.is_file() {
                continue;
            }

            match build_probe(name, &source, &flags, &output) {
                Ok(()) => available = true,
                Err(error) if allow => crate::status::warning(format_args!(
                    "{error}\nnote: the tests that link {name} are skipped (--allow-missing-prerequisites)"
                )),
                Err(error) => {
                    return Err(format!(
                        "{error}\nnote: or pass --allow-missing-prerequisites to skip the tests that link {name}"
                    ));
                }
            }
        }

        Ok(available.then_some(output))
    }
}

/// Builds probe `name` from `source` into `lib{name}.dylib` (`.so`) and `lib{name}.a` in
/// `output`, unless both are newer than the source.
fn build_probe(name: &str, source: &Path, flags: &[&str], output: &Path) -> Result<(), String> {
    let (suffix, shared) = if cfg!(target_os = "macos") {
        ("dylib", "-dynamiclib")
    } else {
        ("so", "-shared")
    };
    let library = output.join(format!("lib{name}.{suffix}"));
    let archive = output.join(format!("lib{name}.a"));
    let fresh = |path: &Path| -> bool {
        path.metadata()
            .and_then(|m| m.modified())
            .ok()
            .zip(source.metadata().and_then(|m| m.modified()).ok())
            .is_some_and(|(built, source)| built >= source)
    };

    if fresh(&library) && fresh(&archive) {
        return Ok(());
    }

    std::fs::create_dir_all(output).map_err(|error| {
        format!(
            "could not build test probe {name}: cannot create `{}`: {}",
            output.display(),
            jaic::io_reason(&error)
        )
    })?;
    crate::status::row("building", format_args!("test probe {name}"));
    let object = output.join(format!("{name}.o"));
    let mut compile = Command::new("cc");

    compile
        .args(["-O2", "-fPIC", "-Wall", "-Wextra", "-Werror", "-c"])
        .arg(source)
        .arg("-o")
        .arg(&object);
    let mut link = Command::new("cc");

    link.arg(shared)
        .arg(&object)
        .args(flags)
        .arg("-o")
        .arg(&library);
    let mut archiver = Command::new("ar");

    archiver.arg("rcs").arg(&archive).arg(&object);
    run_probe_step(name, &mut compile, &Need::CDriver)?;
    run_probe_step(name, &mut link, &Need::CDriver)?;
    run_probe_step(name, &mut archiver, &Need::Archiver)
}

/// Runs one step of building probe `name`. A program that will not start, or that exits with
/// an error, is an error with the command line and what it printed.
fn run_probe_step(name: &str, command: &mut Command, need: &Need) -> Result<(), String> {
    let program = command.get_program().to_string_lossy().into_owned();
    let line = std::iter::once(command.get_program())
        .chain(command.get_args())
        .map(|word| word.to_string_lossy())
        .collect::<Vec<_>>()
        .join(" ");
    let out = command.output_one_start().map_err(|error| {
        let reason = crate::prerequisite::spawn_error(&error, need, &program, "jacket test");
        format!("could not build test probe {name}: {reason}")
    })?;

    if out.status.success() {
        return Ok(());
    }

    let printed = String::from_utf8_lossy(if out.stderr.is_empty() {
        &out.stdout
    } else {
        &out.stderr
    });

    Err(format!(
        "could not build test probe {name}: `{line}` failed ({}):\n{}",
        out.status,
        printed.trim()
    ))
}

const DEBUG_HELPER: &str = "developer_tools_debug";

/// Libraries the window and thread test drivers link; `window_render_native.py` builds them.
const WINDOW_DRIVER_LIBRARIES: [&str; 4] = [
    "window_clipboard_probe",
    "window_gl_probe",
    "unmapping_protection",
    "thread_sdk_identity",
];

/// Libraries that `tools/native_libs/provided_libs.py` gives a recipe of their own instead of
/// `build_native_libs.py`: name and script. `tools/ci/test_check_native_libs.py` keeps this list in
/// step with `RECIPES` there.
const PROVIDED_LIBRARIES: [(&str, &str); 3] = [
    ("wgpu_native", "tools/bindings/fetch_wgpu_native.py"),
    (
        "platform_io_windows_crash",
        "tools/stdlib/build_platform_io_runtime.py",
    ),
    ("generator_platform", "tools/ci/package_bindings_helpers.py"),
];

/// Where a missing native library comes from: the stdlib's own libraries, a library with its own
/// recipe, or the probes that test drivers link, which `build_native_libs.py` does not build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Stdlib,
    Provided,
    WindowDrivers,
    BindingProbes,
}

impl Source {
    /// The group of library `name`, with any directory in front of it ignored.
    fn of(name: &str) -> Self {
        let name = name.rsplit('/').next().unwrap_or(name);

        if WINDOW_DRIVER_LIBRARIES.contains(&name) {
            Source::WindowDrivers
        } else if PROVIDED_LIBRARIES.iter().any(|(n, _)| *n == name) {
            Source::Provided
        } else if name.ends_with("_probe") {
            Source::BindingProbes
        } else {
            Source::Stdlib
        }
    }

    /// The hint line for the `names` of this group.
    fn hint(self, names: &[&str]) -> String {
        let list = names.join(", ");

        match self {
            Source::Stdlib => format!(
                "native libraries not built ({list}): python3 tools/native_libs/build_native_libs.py"
            ),
            Source::Provided => {
                let recipes: Vec<String> = names
                    .iter()
                    .filter_map(|name| {
                        PROVIDED_LIBRARIES
                            .iter()
                            .find(|(n, _)| n == name)
                            .map(|(n, script)| format!("{n}: {script}"))
                    })
                    .collect();

                format!(
                    "native libraries with their own build script not built ({}); `python3 tools/native_libs/package_native_libs.py --dry-run --platform <platform> --package <dir> --llvm-prefix <dir>` prints each command",
                    recipes.join(", ")
                )
            }
            Source::WindowDrivers => format!(
                "test-driver probe libraries not built ({list}): python3 tools/window_render/window_render_native.py, then add target/window-native to JAIC_NATIVE_LIBS"
            ),
            Source::BindingProbes => format!(
                "test-driver probe libraries not built ({list}): python3 tools/native_libs/build_ci_native_bindings.py --output target/production-bindings/native, then add that directory to JAIC_NATIVE_LIBS"
            ),
        }
    }
}

/// One hint line for each group of missing libraries, each with the command that builds it.
fn library_hints(libraries: &BTreeSet<String>) -> Vec<String> {
    [
        Source::Stdlib,
        Source::Provided,
        Source::WindowDrivers,
        Source::BindingProbes,
    ]
    .into_iter()
    .filter_map(|source| {
        let names: Vec<&str> = libraries
            .iter()
            .map(String::as_str)
            .filter(|name| Source::of(name) == source)
            .collect();
        (!names.is_empty()).then(|| source.hint(&names))
    })
    .collect()
}

/// One line for each build output the failed tests were missing, in a stable order.
pub(super) fn missing(outcomes: &[&Outcome]) -> Vec<String> {
    let mut libraries = BTreeSet::new();
    let (mut debug_helper, mut fixtures) = (false, false);

    for outcome in outcomes {
        let texts = outcome
            .problems
            .iter()
            .cloned()
            .chain([String::from_utf8_lossy(&outcome.stderr).into_owned()]);

        for text in texts {
            for name in missing_libraries(&text) {
                if name.ends_with(DEBUG_HELPER) {
                    debug_helper = true;
                } else {
                    libraries.insert(name);
                }
            }

            fixtures |= text.contains("file_open failed");
        }
    }

    let mut lines = library_hints(&libraries);

    if debug_helper {
        lines.push(format!(
            "`{DEBUG_HELPER}` not built: python3 tools/developer_checks/build_developer_debug.py"
        ));
    }

    if fixtures {
        lines.push(
            "a test could not open a file; if it reads generated fixtures, build them: python3 tools/portable/build_portable.py data"
                .into(),
        );
    }

    lines
}

/// The names in `library 'NAME' not found` (the Apple linker's and jaic's own wording) and in
/// `cannot find -lNAME` (the GNU linker's).
fn missing_libraries(text: &str) -> Vec<String> {
    let mut names = Vec::new();

    for line in text.lines() {
        let Some(at) = line.find("cannot find -l") else {
            continue;
        };
        let name = &line[at + "cannot find -l".len()..];
        let name = name.split([':', ' ']).next().unwrap_or("");

        if !name.is_empty() {
            names.push(name.to_string());
        }
    }

    let mut rest = text;

    while let Some(at) = rest.find("library '") {
        rest = &rest[at + "library '".len()..];
        let Some(end) = rest.find('\'') else {
            break;
        };

        if rest[end + 1..].starts_with(" not found") {
            names.push(rest[..end].to_string());
        }

        rest = &rest[end..];
    }

    names
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod local_prerequisite_tests {
    use super::*;

    #[test]
    fn an_unset_variable_skips_only_a_test_that_declares_it_optional() {
        let mut options = TestOptions::default();

        options.apply("args(\"${JAIC_TEST_FONT_PATH}\")").unwrap();
        let unset = |_: &str| None;
        let set = |_: &str| Some("/fonts/a.ttf".to_string());

        // Not declared: it runs, and fails for the missing variable.
        assert!(optional_skip(&options, &unset).is_none());
        options.apply("optional(JAIC_TEST_FONT_PATH)").unwrap();
        let reason = optional_skip(&options, &unset).unwrap();

        assert!(reason.contains("JAIC_TEST_FONT_PATH"), "{reason}");
        assert!(optional_skip(&options, &set).is_none());
        assert!(optional_skip(&options, &|_: &str| Some(String::new())).is_some());
        // Declared but not used by the arguments: nothing to skip.
        options.args.clear();
        assert!(optional_skip(&options, &unset).is_none());
    }

    #[test]
    fn a_missing_python_or_a_failed_script_is_an_error_with_the_command_to_run() {
        let root = std::env::temp_dir().join(format!("jacket-prepare-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let stdlib = root.join("stdlib");

        std::fs::create_dir_all(stdlib.join("Debug/tests")).unwrap();
        std::fs::create_dir_all(root.join("tools/developer_checks")).unwrap();
        std::fs::write(
            root.join("tools/developer_checks/build_developer_debug.py"),
            "",
        )
        .unwrap();
        let test = stdlib.join("Debug/tests/ownership.jai");

        std::fs::write(&test, "main :: () {}").unwrap();
        let files = [test];

        let mut prerequisites = Prerequisites::new(&super::tests::repo_setups(), &root, &stdlib);
        let error = prerequisites
            .prepare_with("/nowhere/python3", &files, false, false)
            .unwrap_err();

        assert!(
            error.contains("`/nowhere/python3` is not installed, and `jacket test` needs it"),
            "{error}"
        );
        assert!(error.contains("build_developer_debug.py"), "{error}");
        // Which command, or the download page, depends on the package managers of the host.
        let missing = std::io::Error::from(std::io::ErrorKind::NotFound);
        let advice = crate::prerequisite::spawn_error(
            &missing,
            &jaic_toolchain::package::Need::Python,
            "/nowhere/python3",
            "jacket test",
        );

        assert!(error.starts_with(&advice), "{error}");
        #[cfg(unix)]
        {
            let error = prerequisites
                .prepare_with("false", &files, false, false)
                .unwrap_err();

            assert!(
                error.contains("could not build the Debug native helper"),
                "{error}"
            );
            assert!(error.contains("python3 tools/developer_checks"), "{error}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn an_output_built_from_other_sources_stops_the_run_and_names_the_command() {
        let root = test_support::TempDir::new("jacket-stale-setup");
        let stdlib = root.join("stdlib");

        root.write("source", "one");
        root.write("stdlib/A/tests/needs.jai", "helper :: 1;");
        std::fs::create_dir_all(root.join("tools")).unwrap();
        test_support::program::write(
            root.join("tools/build.sh"),
            "#!/bin/sh\nif [ \"$1\" = --check ]; then\n  cmp -s source out/built && exit 0\n  \
             echo 'out/built was made from another source' >&2\n  exit 1\nfi\n\
             mkdir -p out && cp source out/built\n",
        );
        let setups = jacket_config::parse(
            "[[test.setup]]\nname = \"the helper\"\nrun = \"tools/build.sh\"\n\
             mentions = [\"helper\"]\noutputs = [\"out/built\"]\nroot = \"project\"\n\
             check = [\"--check\"]\n",
        )
        .unwrap()
        .test
        .setup;
        let files = [stdlib.join("A/tests/needs.jai")];
        let prepare = |allow| {
            let mut prerequisites = Prerequisites::new(&setups, root.path(), &stdlib);
            let result = prerequisites.prepare(&files, allow);

            result.map(|()| prerequisites.unavailable(&files[0]).unwrap())
        };

        assert_eq!(prepare(false), Ok(None));
        assert_eq!(prepare(false), Ok(None));
        root.write("source", "two");
        let error = prepare(false).unwrap_err();

        assert!(error.contains("the helper is out of date"), "{error}");
        assert!(error.contains("made from another source"), "{error}");
        assert!(error.contains("run `tools/build.sh`"), "{error}");
        assert!(prepare(true).unwrap().unwrap().contains("the helper"));
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_setup_skips_the_tests_that_need_it_only_when_allowed() {
        let root = std::env::temp_dir().join(format!("jacket-refused-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let stdlib = root.join("stdlib");

        std::fs::create_dir_all(root.join("tools")).unwrap();
        std::fs::create_dir_all(stdlib.join("A/tests")).unwrap();

        let program = root.join("tools/download.sh");

        test_support::program::write(&program, "#!/bin/sh\necho 'HTTP Error 403' >&2\nexit 1\n");
        let setups = jacket_config::parse(
            "[[test.setup]]\nname = \"the downloaded cases\"\nrun = \"tools/download.sh\"\n\
             mentions = [\"downloaded/\"]\noutputs = [\"downloaded/cases\"]\n",
        )
        .unwrap()
        .test
        .setup;
        let needs = stdlib.join("A/tests/needs.jai");
        let other = stdlib.join("A/tests/other.jai");

        std::fs::write(&needs, "a :: \"%/downloaded/cases\";").unwrap();
        std::fs::write(&other, "main :: () {}").unwrap();
        let files = [needs.clone(), other.clone()];
        let mut prerequisites = Prerequisites::new(&setups, &root, &stdlib);
        let error = prerequisites.prepare(&files, false).unwrap_err();

        assert!(
            error.contains("could not build the downloaded cases"),
            "{error}"
        );
        assert!(error.contains("HTTP Error 403"), "{error}");
        assert!(error.contains("--allow-missing-prerequisites"), "{error}");
        assert_eq!(prerequisites.unavailable(&needs).unwrap(), None);

        prerequisites.prepare(&files, true).unwrap();
        let reason = prerequisites.unavailable(&needs).unwrap().unwrap();

        assert!(reason.contains("the downloaded cases"), "{reason}");
        assert_eq!(prerequisites.unavailable(&other).unwrap(), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_probes_skip_only_when_allowed_and_real_failures_stay_fatal() {
        let failed = |text: &str| {
            let mut result = Outcome::new(0, Status::Fail);

            result.stderr = text.as_bytes().to_vec();
            result
        };

        for (text, allow, expected) in [
            (
                "library 'rpmalloc_adaptive_probe' not found",
                true,
                Status::Skip,
            ),
            ("library 'window_gl_probe' not found", true, Status::Skip),
            (
                "library 'rpmalloc_adaptive_probe' not found",
                false,
                Status::Fail,
            ),
            ("library 'mbedtls' not found", true, Status::Fail),
            (
                "library 'abi_probe' not found; library 'SDL3' not found",
                true,
                Status::Fail,
            ),
            ("assertion failed", true, Status::Fail),
        ] {
            let mut result = failed(text);

            skip_missing_probe(&mut result, allow);
            assert_eq!(result.status, expected, "{text}, allow={allow}");

            if expected == Status::Skip {
                assert!(
                    result
                        .skip_reason
                        .unwrap()
                        .contains("missing test prerequisite")
                );
            }
        }

        let mut crash = failed("library 'abi_probe' not found");

        crash.crashed = true;
        skip_missing_probe(&mut crash, true);
        assert_eq!(crash.status, Status::Fail);
    }

    #[cfg(unix)]
    #[test]
    fn a_probe_step_that_fails_names_the_command_and_what_it_printed() {
        let mut failing = Command::new("sh");

        failing.args(["-c", "echo 'context.m: no such header' >&2; exit 3"]);
        let error = run_probe_step("window_gl_probe", &mut failing, &Need::CDriver).unwrap_err();

        assert!(
            error.starts_with("could not build test probe window_gl_probe: `sh -c "),
            "{error}"
        );
        assert!(error.ends_with("\ncontext.m: no such header"), "{error}");
        let mut missing = Command::new("/nowhere/cc");
        let error = run_probe_step("window_gl_probe", &mut missing, &Need::CDriver).unwrap_err();

        assert!(error.contains("`/nowhere/cc` is not installed"), "{error}");
    }
}
