//! `jacket test`: builds a project's tests once, then runs each in its own process, in parallel.
//! See docs/tools/jacket-test.md.
//!
//! The pieces: [`discover`] finds the test roots and their files, [`build`] compiles a root's
//! unit tests with the Testing module's Discovery plugin, [`exec`] runs a test program and reads
//! its records, [`golden`] checks golden-output and compile-fail tests, and [`report`] prints
//! results as text, JSON lines or `JUnit` XML. This file plans the run and schedules it.
mod batches;
mod bench;
mod bench_stats;
mod build;
mod coverage;
mod coverage_plan;
mod debugged;
mod deps;
mod deps_store;
mod diff;
pub(crate) mod discover;
pub(crate) mod doctest;
pub(crate) mod exec;
mod filter;
mod golden;
mod jobs;
mod library_location;
mod listing_cache;
mod outcome;
mod partition;
pub(crate) use deps_store::is_entry as is_deps_entry;
pub(crate) use outcome::{Outcome, Status};
pub(crate) mod options;
mod prerequisites;
mod report;
mod review;
mod shared;
mod stages;
pub(crate) mod stdlib;
pub(crate) mod watch;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicUsize};
use std::time::{Duration, Instant};

use build::{Built, Toolchain};
pub(crate) use debugged::DESCRIPTION;
use options::{Target, TestOptions};
use stages::{Chosen, Configured, Prepared, choose, configure, prepare};

use crate::cli::{BenchArgs, TestArgs};

const DEFAULT_TIMEOUT: u64 = 120;
const DEFAULT_SLOW: u64 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    Test,
    Golden,
    CompileFail,
    /// An example in a doc comment.
    Doc,
    Bench,
}

impl Kind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Kind::Test => "test",
            Kind::Golden => "golden",
            Kind::CompileFail => "compile_fail",
            Kind::Doc => "doc",
            Kind::Bench => "bench",
        }
    }
}

/// One test of the run.
#[derive(Clone, Debug)]
pub(crate) struct Case {
    /// Its name in output and filters: `name`, `Root::name` when several roots run.
    pub name: String,
    /// Its name in its program (unit tests), or the file's stem.
    pub local: String,
    pub kind: Kind,
    pub root: usize,
    pub file: PathBuf,
    pub line: u32,
    pub notes: Vec<String>,
    pub options: TestOptions,
    /// What `--run` is given: `local`, or `local/subtest` for each subtest the filters name.
    pub run_as: Vec<String>,
    /// A doc test's block, in its root's `docs`.
    pub doc: Option<usize>,
    /// The cases of a `@cases` test, known when only listing.
    pub cases: Vec<String>,
}

impl Case {
    /// Why a board skips it: it builds a host program to run (golden tests and doc examples that
    /// run), which a board cannot start. Unit tests, benchmarks and the cases that only compile
    /// need no host program.
    fn board_skip(&self, roots: &[discover::Root], check_only: bool) -> Option<&'static str> {
        (!matches!(self.kind, Kind::Test | Kind::Bench) && !self.compiles_only(roots, check_only))
            .then_some("it runs a host program; a board target runs unit tests only")
    }

    /// Whether it only compiles, so it runs on any target (compile-fail tests, golden tests
    /// marked `check_only`, `no_run` and `compile_fail` doc tests).
    fn compiles_only(&self, roots: &[discover::Root], check_only: bool) -> bool {
        match self.doc {
            Some(doc) => {
                check_only
                    || !matches!(
                        roots[self.root].docs[doc].mode,
                        doctest::Mode::Run | doctest::Mode::ShouldFail
                    )
            }
            None => check_only || self.options.check_only || self.kind == Kind::CompileFail,
        }
    }
}

/// The settings of a run, after jacket.toml, the profile and the flags.
struct Settings {
    jobs: usize,
    timeout: u64,
    slow: u64,
    retries: u32,
    fail_fast: bool,
    flaky_fails: bool,
    needs: Vec<String>,
    keep_temp: bool,
    accept: bool,
    create_missing: bool,
    /// The seed of property tests: `--seed`, else drawn once for the run.
    seed: u64,
    isolate: bool,
    capture: bool,
    /// `--allow-missing-prerequisites`: a missing test-driver probe skips its tests.
    allow_missing_prerequisites: bool,
}

/// Everything the workers share.
struct Plan {
    cases: Vec<Case>,
    roots: Vec<discover::Root>,
    root_flags: Vec<Vec<String>>,
    built: Vec<Option<Built>>,
    /// Each root's doc examples built together, once the run knows which of them run.
    /// Doc examples and golden programs built together, each group on first use.
    batches: std::sync::OnceLock<batches::Batches>,
    toolchain: Toolchain,
    settings: Settings,
    work: PathBuf,
    stdlib: PathBuf,
    /// The folder with `jacket.toml`, written `$ROOT` in compile-fail output.
    project: PathBuf,
    temp_counter: AtomicUsize,
    stop: AtomicBool,
    coverage: Option<coverage::Coverage>,
    /// The project's test setups, with the test sources they were checked against.
    prerequisites: std::sync::Mutex<prerequisites::Prerequisites>,
    /// The target is a board (`--target` names one): cases that need a host program are skipped.
    on_board: bool,
}

/// What workers tell the reporter.
pub(crate) enum Message {
    Started(usize),
    Slow(usize, Duration),
    Done(Box<Outcome>),
}

fn fail(message: impl std::fmt::Display) -> ExitCode {
    crate::status::error(format_args!("{message}"));
    ExitCode::from(2)
}

pub(crate) fn host_os() -> &'static str {
    match std::env::consts::OS {
        "macos" => "macos",
        "windows" => "windows",
        _ => "linux",
    }
}

pub(crate) fn host_cpu() -> &'static str {
    match std::env::consts::ARCH {
        "aarch64" => "arm64",
        _ => "x64",
    }
}

/// `args` with every path the user wrote made absolute from `cwd`: the one place where the
/// current directory is applied to them (`--path`, `--junit` and the paths among the jaic flags).
fn resolve_paths(args: &TestArgs, cwd: &Path) -> TestArgs {
    let mut args = args.clone();
    let outputs = args
        .junit
        .iter_mut()
        .chain(args.coverage_out.iter_mut())
        .chain(args.coverage_baseline.iter_mut())
        .chain(args.coverage_record.iter_mut())
        .chain(args.coverage_summary.iter_mut())
        .chain(args.partition_times.iter_mut());

    for path in args
        .path
        .iter_mut()
        .chain(args.coverage_include.iter_mut())
        .chain(args.changed.iter_mut())
        .chain(outputs)
    {
        *path = cwd.join(&*path);
    }

    crate::compile::absolute_flag_paths(&mut args.jaic_args, cwd);
    args
}

/// What to run a case as, from the filters that select it: `None` when none does.
fn select(case: &Case, filters: &[String], exact: bool) -> Option<Vec<String>> {
    if filters.is_empty() {
        return Some(vec![case.local.clone()]);
    }

    let matches = |pattern: &str, name: &str| {
        if exact {
            name == pattern
        } else {
            name.contains(pattern)
        }
    };

    if filters.iter().any(|f| matches(f, &case.name)) {
        return Some(vec![case.local.clone()]);
    }

    if case.kind != Kind::Test {
        return None;
    }

    // `test/subtest`: the test, asked to run the subtests the filters name, each once.
    let mut subtests: Vec<String> = Vec::new();

    for f in filters {
        if let Some((top, sub)) = f.split_once('/')
            && matches(top, &case.name)
        {
            let path = format!("{}/{sub}", case.local);

            if !subtests.contains(&path) {
                subtests.push(path);
            }
        }
    }

    (!subtests.is_empty()).then_some(subtests)
}

/// The entries of [`filter::KINDS`] a case has.
fn kinds_of(case: &Case, snapshot: bool) -> Vec<&'static str> {
    let has_note = |name: &str| case.notes.iter().any(|n| n.split('(').next() == Some(name));

    match case.kind {
        Kind::Test => {
            let mut kinds = Vec::new();
            let property = has_note("property");
            let compile_time = has_note("compile_time");

            if !property && !compile_time {
                kinds.push("unit");
            }

            if property {
                kinds.push("property");
            }

            if compile_time {
                kinds.push("compile_time");
            }

            if snapshot && uses_snapshots(&case.file, case.line) {
                kinds.push("snapshot");
            }

            kinds
        }
        Kind::Golden => vec!["golden"],
        Kind::CompileFail => vec!["compile_fail"],
        Kind::Doc => vec!["doc"],
        Kind::Bench => vec!["bench"],
    }
}

/// Whether the procedure that starts at `line` of `file` calls `expect_snapshot`: its text runs
/// to the first line that starts with `}`.
fn uses_snapshots(file: &Path, line: u32) -> bool {
    let source = std::fs::read_to_string(file).unwrap_or_default();

    source
        .lines()
        .skip(line.saturating_sub(1) as usize)
        .take_while(|l| !l.starts_with('}'))
        .any(|l| l.contains("expect_snapshot("))
}

/// A test file as a filter can write it: relative to the root, to `cwd`, and as it is on disk.
fn file_spellings(file: &Path, root: &discover::Root, cwd: &Path) -> Vec<String> {
    [&root.dir, cwd]
        .iter()
        .filter_map(|base| file.strip_prefix(base).ok())
        .map(jacket_config::slashed)
        .chain([jacket_config::slashed(file)])
        .collect()
}

/// Whether `expr` could select a test of `file`, which is not built yet.
fn expr_could_select(
    expr: &filter::FilterExpr,
    file: &Path,
    root: &discover::Root,
    cwd: &Path,
) -> bool {
    expr.could_select(
        [&root.module, &root.label],
        &file_spellings(file, root, cwd),
    )
}

/// Whether `expr` selects `case`.
fn expr_selects(expr: &filter::FilterExpr, case: &Case, root: &discover::Root, cwd: &Path) -> bool {
    let kinds = kinds_of(case, expr.uses_snapshot_kind());
    let files = file_spellings(&case.file, root, cwd);

    expr.matches(&filter::Subject {
        names: [&case.name, &case.local],
        modules: [&root.module, &root.label],
        files: &files,
        kinds: &kinds,
    })
}

pub(crate) fn run(args: &TestArgs, cwd: &Path, bench: Option<&BenchArgs>) -> ExitCode {
    if !args.watch {
        return run_once(args, cwd, bench, &mut watch::Watched::default(), None);
    }

    if bench.is_some() {
        return fail("`jacket bench` has no --watch");
    }

    watch::run(args, cwd)
}

/// Whether the flags select a case of `kind`: benchmarks for `jacket bench`, and doc examples
/// for `--doc` (never for `--no-doc`).
fn kind_selected(kind: Kind, args: &TestArgs, bench: bool) -> bool {
    let is_bench = kind == Kind::Bench;

    if is_bench != bench && (bench || !args.list) {
        return false;
    }

    let is_doc = kind == Kind::Doc;
    !((args.doc && !is_doc) || (args.no_doc && is_doc))
}

/// Moves the `-interp` flag among the arguments for jaic into `args`, and rejects the modes that
/// do not run tests (`-check`, `-deps`) or that conflict.
fn take_forwarded_modes(args: &mut TestArgs) -> Result<(), String> {
    let forwarded = jaic_cli_args::arguments::target_flags(&args.jaic_args)?;

    jaic_cli_args::cli::Mode::from_flags(forwarded.check, forwarded.interp, forwarded.deps)
        .map_err(|error| error.message)?;

    if forwarded.deps {
        return Err("use `jacket test --list --deps` to list test dependencies".into());
    }

    if forwarded.check && !args.check_only {
        return Err(
            "`-check` does not run tests; use `--check-only` to type-check tests and doc examples"
                .into(),
        );
    }

    args.interp |= forwarded.interp;
    args.jaic_args = forwarded.without_modes(std::mem::take(&mut args.jaic_args));

    let forwarded: Vec<std::ffi::OsString> = args.jaic_args.iter().map(Into::into).collect();
    let names_a_machine = args.target.is_some() || args.os.is_some() || args.cpu.is_some();

    if !names_a_machine && !crate::target::names_a_machine(&forwarded) {
        args.target = crate::target::default_target();
    }

    Ok(())
}

/// Builds the test-driver probe libraries `files` need and adds their folder to the library
/// search path of every compile `toolchain` makes.
fn link_probes(
    toolchain: &mut Toolchain,
    prerequisites: &mut prerequisites::Prerequisites,
    files: &[PathBuf],
    allow_missing: bool,
) -> Result<(), String> {
    if let Some(probes) = prerequisites.prepare_probes(files, allow_missing)? {
        let path = serde_json::to_string(&probes.to_string_lossy()).expect("serialize path");

        toolchain.flags.extend(["-add".into(), format!("#run {{ C :: #import \"Compiler\"; C.compiler_add_library_search_directory({path}); }}")]);
        toolchain.environment_flags = 2;
    }

    Ok(())
}

/// One run of the selected tests. `watched` is told which folders and test files the run
/// used; `only` narrows the run to the cases of these test files.
fn run_once(
    args: &TestArgs,
    cwd: &Path,
    bench_args: Option<&BenchArgs>,
    watched: &mut watch::Watched,
    only: Option<&std::collections::BTreeSet<PathBuf>>,
) -> ExitCode {
    watched.clear();
    let bench = bench_args.is_some();
    let mut resolved = resolve_paths(args, cwd);

    if let Err(error) = take_forwarded_modes(&mut resolved) {
        return fail(error);
    }

    let args = &resolved;
    let cfg = match configure(args, cwd, bench) {
        Ok(cfg) => cfg,
        Err(code) => return code,
    };
    let mut prep = match prepare(args, &cfg, cwd, bench, watched) {
        Ok(prep) => prep,
        Err(code) => return code,
    };
    let debugged = jacket_config::env::DEBUG_TEST_DIR.get().map(PathBuf::from);

    if let Some(dir) = &debugged {
        if let Some(refused) = debugged::refused(args, &prep) {
            return fail(refused);
        }

        // Built where the debugger keeps it for as long as it is debugged.
        prep.work.clone_from(dir);
    }

    let chosen = match choose(args, &cfg, &mut prep, cwd, bench, only, watched) {
        Ok(chosen) => chosen,
        Err(code) => return code,
    };
    let Configured {
        settings,
        project_dir,
        target,
        on_board,
        ..
    } = cfg;
    let Prepared {
        toolchain,
        prerequisites,
        stdlib,
        roots,
        root_flags,
        output,
        work,
        cross_skip,
        ..
    } = prep;
    let Chosen {
        selected,
        narrowed,
        owned,
        built,
        coverage,
        discovery_toolchain,
    } = chosen;

    if let Some(dir) = &debugged {
        return debugged::describe(
            dir,
            &selected,
            &roots,
            &built,
            &root_flags,
            &toolchain,
            &settings,
        );
    }

    let list = args.list;
    let mut reporter = report::Reporter::new(
        args.format,
        args.junit.clone(),
        cwd,
        args.interp,
        settings.capture,
        args.quiet,
    );

    if list {
        // Which folders were searched depends on the current directory, so say which.
        for root in &roots {
            crate::status::row("root", root.shown(cwd));
        }

        if args.deps {
            let listing = deps::Listing {
                root_flags: &root_flags,
                work: &work,
                toolchain: &discovery_toolchain,
                bench,
                jobs: settings.jobs,
            };

            if let Err(error) = deps::print(&selected, &roots, &listing) {
                let _ = std::fs::remove_dir_all(&work);
                return fail(error);
            }
        } else {
            reporter.list(&selected);
        }

        let _ = std::fs::remove_dir_all(&work);

        return ExitCode::SUCCESS;
    }

    // The files of the selected tests only, so a filter or a partition shares the check too.
    if args.check_only
        && !bench
        && !check_roots(
            &roots,
            owned.as_ref().expect("set under --check-only"),
            &root_flags,
            &work,
            &toolchain,
            settings.jobs.min(4),
        )
    {
        let _ = std::fs::remove_dir_all(&work);
        return ExitCode::from(2);
    }

    if selected.is_empty() {
        let _ = std::fs::remove_dir_all(&work);

        if narrowed {
            crate::status::row("note", "the changed files affect no test; nothing to run");
            reporter.run_started(0, settings.jobs);

            // The report files of a run are written for an empty one too.
            return match reporter.summary(&[], &[], 0, std::time::Duration::ZERO, false) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => fail(error),
            };
        }

        return fail(if bench {
            "no benchmarks match"
        } else {
            "no tests match"
        });
    }

    if let Some(bench_args) = bench_args {
        let baselines = match bench::baselines(bench_args, &output) {
            Ok(dir) => dir,
            Err(error) => return fail(error),
        };
        let code = bench::run(&bench::Run {
            cases: &selected,
            roots: &roots,
            built: &built,
            toolchain: &toolchain,
            settings: &settings,
            target: &target,
            needs: &settings.needs,
            project_dir: &project_dir,
            baselines: &baselines,
            args: bench_args,
        });
        let _ = std::fs::remove_dir_all(&work);

        return code;
    }

    let plan = Plan {
        cases: selected,
        roots,
        root_flags,
        built,
        batches: std::sync::OnceLock::new(),
        stdlib,
        project: project_dir.clone(),
        prerequisites: std::sync::Mutex::new(prerequisites),
        toolchain,
        settings,
        work,
        temp_counter: AtomicUsize::new(0),
        stop: AtomicBool::new(false),
        coverage,
        on_board,
    };
    execute(&plan, &target, cross_skip.as_deref(), &mut reporter)
}

/// A seed for a run that was not given one: the clock mixed with the process id.
fn random_seed() -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let mixed = (nanos as u64) ^ (u64::from(std::process::id()) << 32);

    // Keep it short enough to type: a decimal number of at most nine digits.
    mixed.wrapping_mul(0x9e37_79b9_7f4a_7c15) % 1_000_000_000
}

/// The capabilities the machine has: those of `--needs` and `JACKET_NEEDS` together, else `[test] needs`. The
/// result is also what every program the run starts is told in `JACKET_NEEDS`.
pub(crate) fn declared_needs(flag: &[String], configured: &[String]) -> Vec<String> {
    let mut needs = flag.to_vec();

    if let Some(list) = jacket_config::env::NEEDS.get() {
        needs.extend(split_needs(&list));
    }

    if needs.is_empty() {
        needs = configured.to_vec();
    }

    needs.sort();
    needs.dedup();
    exec::declare_needs(&needs);

    needs
}

fn split_needs(list: &str) -> Vec<String> {
    list.split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The run's settings from the flags over `[test]` (and `[test.profile.<profile>]`, when there is
/// one), and the runner.
fn settings(
    args: &TestArgs,
    profile: &str,
    config: Option<&jacket_config::Test>,
    cwd: &Path,
    config_dir: Option<&Path>,
) -> Result<(Settings, Vec<String>), String> {
    let mut run_settings = config.map_or_default(jacket_config::Test::run);

    if let Some(over) = config.and_then(|c| c.profile.get(profile)) {
        run_settings = run_settings.overlaid(over);
    }

    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let capture = !args.no_capture;
    let settings = Settings {
        jobs: if capture {
            args.jobs.or(run_settings.jobs).unwrap_or(threads).max(1)
        } else {
            1
        },
        timeout: args
            .timeout
            .or(run_settings.timeout)
            .unwrap_or(DEFAULT_TIMEOUT),
        slow: run_settings.slow.unwrap_or(DEFAULT_SLOW),
        retries: args.retries.or(run_settings.retries).unwrap_or(0),
        fail_fast: if args.no_fail_fast {
            false
        } else {
            args.fail_fast || run_settings.fail_fast.unwrap_or(false)
        },
        flaky_fails: run_settings.flaky_fails.unwrap_or(false),
        needs: declared_needs(&args.needs, &run_settings.needs),
        keep_temp: args.keep_temp,
        accept: args.accept,
        create_missing: args.create_missing,
        seed: args.seed.unwrap_or_else(random_seed),
        isolate: !args.no_isolation,
        capture,
        allow_missing_prerequisites: args.allow_missing_prerequisites,
    };
    // Tests run in their own folders, so a file the runner names is resolved where it was
    // written: `--runner` from here, `[test] runner` beside jacket.toml.
    let runner = match (&args.runner, run_settings.runner) {
        (Some(runner), _) => runner_words(runner, cwd),
        (None, Some(runner)) => runner_words(&runner, config_dir.unwrap_or(cwd)),
        (None, None) => Vec::new(),
    };

    Ok((settings, runner))
}

/// The words of a runner command, with each that names a file under `base` made absolute.
/// The runner to use: `--runner`, else the target's, else the settings'.
fn choose_runner(
    args: &TestArgs,
    runner: Vec<String>,
    target_runner: Option<String>,
    dir: &Path,
) -> Vec<String> {
    match target_runner {
        Some(words) if args.runner.is_none() => runner_words(&words, dir),
        _ => runner,
    }
}

fn runner_words(runner: &str, base: &Path) -> Vec<String> {
    runner
        .split_whitespace()
        .map(|word| {
            let path = base.join(word);

            if Path::new(word).is_relative() && path.is_file() {
                path.to_string_lossy().into_owned()
            } else {
                word.to_string()
            }
        })
        .collect()
}

/// Every test of the roots: their unit tests, golden tests and compile-fail tests. Problems
/// with notes are printed as warnings.
fn cases(roots: &[discover::Root], built: &[Option<Built>]) -> Vec<Case> {
    let several = roots.len() > 1;
    let mut cases = Vec::new();
    let mut headers: BTreeMap<PathBuf, TestOptions> = BTreeMap::new();
    let mut warnings = Vec::new();
    let mut header_of = |file: &Path, warnings: &mut Vec<String>| -> TestOptions {
        headers
            .entry(file.to_path_buf())
            .or_insert_with(|| {
                let notes =
                    options::header_notes(&std::fs::read_to_string(file).unwrap_or_default());
                let (options, problems) = TestOptions::default().with_notes(&notes);

                warnings.extend(
                    problems
                        .into_iter()
                        .map(|p| format!("{}: {p}", file.display())),
                );
                options
            })
            .clone()
    };

    for (index, root) in roots.iter().enumerate() {
        let name = |local: &str| {
            if several {
                format!("{}::{local}", root.label)
            } else {
                local.to_string()
            }
        };

        if let Some(built) = &built[index] {
            for entry in &built.entries {
                let header = header_of(&entry.file, &mut warnings);
                let (options, problems) = header.with_notes(&entry.notes);

                warnings.extend(
                    problems
                        .into_iter()
                        .map(|p| format!("{}:{}: {p}", entry.file.display(), entry.line)),
                );
                cases.push(Case {
                    name: name(&entry.name),
                    local: entry.name.clone(),
                    kind: if entry.kind == "bench" {
                        Kind::Bench
                    } else {
                        Kind::Test
                    },
                    root: index,
                    file: entry.file.clone(),
                    line: entry.line,
                    notes: entry.notes.clone(),
                    options,
                    run_as: vec![entry.name.clone()],
                    doc: None,
                    cases: built
                        .cases
                        .iter()
                        .filter(|(test, _)| *test == entry.name)
                        .map(|(_, case)| case.clone())
                        .collect(),
                });
            }
        }

        for (file, reason) in &root.unavailable {
            let local = file
                .file_stem()
                .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());
            let mut options = header_of(file, &mut warnings);

            options.unavailable = Some(reason.clone());
            cases.push(Case {
                name: name(&local),
                local: local.clone(),
                kind: Kind::Test,
                root: index,
                file: file.clone(),
                line: 1,
                notes: Vec::new(),
                options,
                run_as: vec![local],
                doc: None,
                cases: Vec::new(),
            });
        }

        for (files, kind) in [
            (&root.golden, Kind::Golden),
            (&root.compile_fail, Kind::CompileFail),
        ] {
            for file in files {
                // The path below `tests/`, so `compile_fail/bad` and `faults/overflow`.
                let local = file
                    .strip_prefix(root.dir.join("tests"))
                    .unwrap_or(file)
                    .with_extension("")
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");

                cases.push(Case {
                    name: name(&local),
                    local: local.clone(),
                    kind,
                    root: index,
                    file: file.clone(),
                    line: 1,
                    notes: options::header_notes(
                        &std::fs::read_to_string(file).unwrap_or_default(),
                    ),
                    options: header_of(file, &mut warnings),
                    run_as: vec![local],
                    doc: None,
                    cases: Vec::new(),
                });
            }
        }

        // Doc tests are named for their module, so they need no root prefix.
        for (doc, block) in root.docs.iter().enumerate() {
            for problem in &block.problems {
                warnings.push(format!(
                    "{}:{}: {problem}",
                    block.file.display(),
                    block.line
                ));
            }

            let local = format!("doc: {}", block.name);

            cases.push(Case {
                name: local.clone(),
                local: local.clone(),
                kind: Kind::Doc,
                root: index,
                file: block.file.clone(),
                line: block.line,
                notes: Vec::new(),
                options: block.options.clone(),
                run_as: vec![local],
                doc: Some(doc),
                cases: Vec::new(),
            });
        }
    }

    for warning in &warnings {
        crate::status::warning(format_args!("{warning}"));
    }

    cases
}

/// Runs the plan's tests, reports them, and gives the exit status.
fn execute(
    plan: &Plan,
    target: &Target,
    cross_skip: Option<&str>,
    reporter: &mut report::Reporter,
) -> ExitCode {
    let started = Instant::now();

    reporter.run_started(plan.cases.len(), plan.settings.jobs);
    let mut outcomes = Vec::new();
    // Skips are decided before anything runs.
    let mut to_run = Vec::new();
    let mut lacking_runner = 0;

    for (index, case) in plan.cases.iter().enumerate() {
        let reason = case
            .options
            .skip_reason(target, &plan.settings.needs)
            .or_else(|| {
                prerequisites::optional_skip(&case.options, &jacket_config::env::for_program)
            })
            .or_else(|| {
                plan.on_board
                    .then(|| {
                        case.board_skip(&plan.roots, plan.toolchain.check_only)
                            .map(String::from)
                    })
                    .flatten()
            })
            .or_else(|| {
                (!case.compiles_only(&plan.roots, plan.toolchain.check_only))
                    .then(|| cross_skip.map(String::from))
                    .flatten()
            });

        match reason {
            Some(reason) => {
                if cross_skip == Some(reason.as_str()) {
                    lacking_runner += 1;
                    continue;
                }

                let mut outcome = Outcome::new(index, Status::Skip);

                outcome.skip_reason = Some(reason);
                reporter.finished(&plan.cases[index], &outcome);
                outcomes.push(outcome);
            }
            None => to_run.push(index),
        }
    }

    // A run that cannot start the programs it built passed nothing: say so, as a missing tool does.
    if lacking_runner > 0 {
        return fail(format!(
            "{lacking_runner} tests were not run: the target is not this machine's and has no runner\nhelp: name a runner with `--runner COMMAND` or `runner` under `[target.NAME]` in jacket.toml, or run with `--interp`"
        ));
    }

    let files: Vec<PathBuf> = to_run
        .iter()
        .map(|&index| plan.cases[index].file.clone())
        .collect();

    let mut skipped_for_setup = Vec::new();

    {
        let mut prerequisites = plan
            .prerequisites
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        if let Err(error) = prerequisites.prepare(&files, plan.settings.allow_missing_prerequisites)
        {
            return fail(error);
        }

        for &index in &to_run {
            match prerequisites.unavailable(&plan.cases[index].file) {
                Ok(Some(reason)) => skipped_for_setup.push((index, reason)),
                Ok(None) => {}
                Err(error) => return fail(error),
            }
        }
    }

    for (index, reason) in skipped_for_setup {
        let mut outcome = Outcome::new(index, Status::Skip);

        outcome.skip_reason = Some(reason);
        reporter.finished(&plan.cases[index], &outcome);
        outcomes.push(outcome);
        to_run.retain(|&run| run != index);
    }


    let _ = plan.batches.set(batches::Batches::plan(plan, &to_run));
    let (parallel, serial) = jobs::jobs(plan, &to_run);

    for (jobs, threads) in [(parallel, plan.settings.jobs), (serial, 1)] {
        jobs::run_jobs(plan, jobs, threads, &mut |message| match message {
            Message::Started(case) => reporter.started(&plan.cases[case]),
            Message::Slow(case, elapsed) => reporter.slow(&plan.cases[case], elapsed),
            Message::Done(mut outcome) => {
                if plan.cases[outcome.case].kind != Kind::CompileFail {
                    prerequisites::skip_missing_probe(
                        &mut outcome,
                        plan.settings.allow_missing_prerequisites,
                    );
                }

                reporter.finished(&plan.cases[outcome.case], &outcome);
                outcomes.push(*outcome);
            }
        });
    }

    // Tests finish in any order; the report that follows is the same from run to run.
    outcomes.sort_by_key(|outcome| outcome.case);
    let not_run = plan.cases.len() - outcomes.len();
    let failed = outcomes
        .iter()
        .any(|o| o.status.fails(plan.settings.flaky_fails));

    let reported = reporter.summary(
        &plan.cases,
        &outcomes,
        not_run,
        started.elapsed(),
        plan.settings.flaky_fails,
    );
    let mut report_failed = false;

    if let Err(error) = reported {
        crate::status::error(format_args!("{error}"));
        report_failed = true;
    }

    let mut coverage_dropped = false;

    if let Some(coverage) = &plan.coverage {
        match coverage.report(reporter.is_human()) {
            Ok(verdict) => coverage_dropped = verdict == coverage::Verdict::Dropped,
            Err(error) => {
                crate::status::error(format_args!("{error}"));
                report_failed = true;
            }
        }
    }

    if outcomes.iter().all(|o| o.kept_temp.is_none()) {
        let _ = std::fs::remove_dir_all(&plan.work);
    } else {
        // Keep the failed tests' folders; the builds can go.
        for entry in std::fs::read_dir(&plan.work)
            .into_iter()
            .flatten()
            .flatten()
        {
            if entry.file_name() != "temp" {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }

    if failed || coverage_dropped {
        ExitCode::from(1)
    } else if report_failed {
        ExitCode::from(2)
    } else {
        ExitCode::SUCCESS
    }
}

/// The roots whose unit tests to type-check in the part that keeps `kept`: those whose first test
/// in `selected` is in `kept`. Every part names its roots from the same `selected` list, so each
/// root is checked by exactly one part. A root is checked whole: its test files are one module,
/// and a file may use what another declares.
fn checked_roots(selected: &[Case], kept: &[Case]) -> BTreeSet<usize> {
    let kept: BTreeSet<&str> = kept.iter().map(|case| case.name.as_str()).collect();
    let mut seen = BTreeSet::new();
    let mut owned = BTreeSet::new();

    for case in selected.iter().filter(|case| case.kind == Kind::Test) {
        if seen.insert(case.root) && kept.contains(case.name.as_str()) {
            owned.insert(case.root);
        }
    }

    owned
}

/// Type-checks the unit tests of the `owned` roots, `jobs` roots at once, for the target of
/// `toolchain`, printing each root that does not. Whether all of them passed.
fn check_roots(
    roots: &[discover::Root],
    owned: &BTreeSet<usize>,
    root_flags: &[Vec<String>],
    work: &Path,
    toolchain: &Toolchain,
    jobs: usize,
) -> bool {
    let passed = crate::parallel::map(roots, jobs, |i, root| {
        if !owned.contains(&i) || (root.unit.is_empty() && root.modules.is_empty()) {
            return true;
        }

        let work = work.join(format!("check-{i}"));

        match build::check_unit(&root.unit, &root.modules, &root_flags[i], &work, toolchain) {
            Ok(()) => true,
            Err(output) => {
                crate::status::error(format_args!(
                    "the tests in {} do not compile for {}\n{output}",
                    root.dir.join("tests").display(),
                    toolchain.os
                ));
                false
            }
        }
    });

    passed.into_iter().all(|passed| passed)
}

/// A root's build: nothing to build, the built program, or the compile errors.
type BuildResult = Result<Option<Built>, String>;

/// How many roots build at once, and how many keep a waiting compiler under `--interp`.
struct Workers {
    builds: usize,
    warm: usize,
}

/// Builds every root's unit tests, `workers.builds` at a time. Under `--interp` the first
/// `workers.warm` roots (the test workers that run at once) keep their compiler waiting for the
/// run; the others compile again when they run, so no more processes sit idle than can work.
fn build_all(
    roots: &[discover::Root],
    root_flags: &[Vec<String>],
    work: &Path,
    toolchain: &Toolchain,
    listing: Option<build::Listing>,
    bench: bool,
    workers: Workers,
) -> Vec<BuildResult> {
    crate::parallel::map(roots, workers.builds, |i, root| {
        let (files, modules) = if bench {
            (
                &root.bench,
                root.modules.iter().filter(|m| m.bench).cloned().collect(),
            )
        } else {
            (&root.unit, root.modules.clone())
        };

        if files.is_empty() && modules.is_empty() {
            return Ok(None);
        }

        build::unit(
            files,
            &modules,
            &root_flags[i],
            &work.join(format!("build-{i}")),
            toolchain,
            listing,
            i < workers.warm,
        )
        .map(Some)
    })
}

#[cfg(test)]
mod tests;
