//! The first three steps of a test run: the settings, what the tests need, and which tests to run.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use super::build::{self, Built, Toolchain};
use super::coverage_plan::coverage_for;
use super::options::{RunMode, Target};
use super::partition::keep_part;
use super::{
    Case, Settings, Workers, build_all, cases, checked_roots, choose_runner, coverage, deps,
    deps_store, discover, expr_selects, fail, filter, host_cpu, host_os, kind_selected,
    link_probes, partition, prerequisites, review, select, settings, stdlib, watch,
};
use crate::cli::TestArgs;
use crate::{project, tools};

/// The run's settings, target and flags, from the command line and `jacket.toml`.
pub(super) struct Configured {
    pub(super) loaded: Option<jacket_config::Loaded>,
    pub(super) settings: Settings,
    pub(super) runner: Vec<String>,
    pub(super) project_dir: PathBuf,
    /// The folders `[test] paths` names.
    pub(super) test_paths: Vec<PathBuf>,
    pub(super) filter_expr: Option<filter::FilterExpr>,
    /// The compiler flags every compile of the run starts with.
    pub(super) flags: Vec<String>,
    pub(super) os: String,
    pub(super) cpu: String,
    pub(super) target: Target,
    pub(super) on_board: bool,
}

/// Reads the settings, target and compiler flags of a run. `Err` is the exit code of a run that
/// ends here: a failure, or a command that only prints (`--print-profile`, `--roots`, `--review`).
pub(super) fn configure(args: &TestArgs, cwd: &Path, bench: bool) -> Result<Configured, ExitCode> {
    let loaded = match project::load(cwd) {
        Ok(loaded) => loaded,
        Err(error) => return Err(fail(error)),
    };

    if let Some(loaded) = &loaded
        && let Err(error) = project::check_toolchain(loaded)
    {
        return Err(fail(error));
    }

    let build_profile = match crate::profile::for_tests(
        args.profile.as_deref(),
        args.release,
        bench,
        loaded.as_ref().map(|l| &l.config),
    ) {
        Ok(profile) => {
            let flags: Vec<&str> = args.jaic_args.iter().map(String::as_str).collect();

            crate::profile::with_flags(profile, &flags)
        }
        Err(error) => return Err(fail(error)),
    };

    if args.print_profile {
        print!("{}", build_profile.show());
        return Err(ExitCode::SUCCESS);
    }

    let config = loaded.as_ref().map(|l| &l.config.test);
    let config_dir = loaded.as_ref().map(jacket_config::Loaded::dir);
    let (target_flags, target_runner) = match args
        .target
        .as_deref()
        .map(|name| crate::target::for_tests(name, loaded.as_ref().map(|l| &l.config)))
    {
        Some(Ok(found)) => found,
        Some(Err(error)) => return Err(fail(error)),
        None => (Vec::new(), None),
    };
    let (settings, runner) = match settings(args, &build_profile.name, config, cwd, config_dir)
        .and_then(|(settings, runner)| {
            let runner = choose_runner(args, runner, target_runner, config_dir.unwrap_or(cwd));
            crate::prerequisite::runner(&runner, "jacket test").map(|()| (settings, runner))
        }) {
        Ok(found) => found,
        Err(error) => return Err(fail(error)),
    };
    let project_dir = loaded.as_ref().map_or(cwd, |l| l.dir()).to_path_buf();
    let ignore = loaded.as_ref().map_or_else(Vec::new, |l| {
        jacket_config::test_roots::ignore_patterns(&l.config)
    });
    let test_paths = match config.map_or(Ok(Vec::new()), |c| {
        discover::expand(&c.paths.0, &project_dir, &ignore)
    }) {
        Ok(found) => found,
        Err(error) => return Err(fail(format!("in `[test] paths`, {error}"))),
    };

    if args.roots {
        for root in discover::roots(&args.path, &test_paths, &project_dir, cwd) {
            println!("{}", root.display());
        }

        return Err(ExitCode::SUCCESS);
    }

    if args.review {
        use std::io::IsTerminal;
        let roots = discover::roots(&args.path, &test_paths, &project_dir, cwd);

        return Err(review::run(
            &roots,
            cwd,
            std::io::stdin().is_terminal(),
            &mut std::io::stdin().lock(),
            &mut std::io::stdout(),
        ));
    }

    let filter_expr = match args.filter_expr.as_deref().map(filter::FilterExpr::parse) {
        Some(Ok(expr)) => Some(expr),
        Some(Err(error)) => return Err(fail(error)),
        None => None,
    };
    // On a board only the unit tests run; the cases that need a host program are skipped
    // (`Case::board_skip`).
    let on_board = target_flags.iter().any(|flag| flag.starts_with('+'));
    let mut flags = target_flags;

    if let Some(os) = &args.os {
        flags.extend(["-os".to_string(), os.clone()]);
    }

    if let Some(cpu) = &args.cpu {
        flags.extend(["-cpu".to_string(), cpu.clone()]);
    }

    // The project's import folders, `[experimental]` settings and build profile reach tests as
    // they reach `jacket build`, and the user's own flags come last and win.
    let user_flags: Vec<std::ffi::OsString> = args.jaic_args.iter().map(Into::into).collect();

    match crate::compile::project_flags(&user_flags, loaded.as_ref(), &build_profile) {
        Ok(project) => flags.extend(
            project
                .into_iter()
                .map(|flag| flag.to_string_lossy().into_owned()),
        ),
        Err(error) => return Err(fail(error)),
    }

    flags.extend(args.jaic_args.iter().cloned());
    let parsed = match jaic_cli_args::arguments::target_flags(&flags) {
        Ok(parsed) => parsed,
        Err(error) => return Err(fail(error)),
    };
    let mut effective = jaic::sema::Options::host();

    // Metadata is also needed by compile-only cases. The compiler checks native link
    // eligibility only when a case actually builds a program; valid modes share OS/CPU defaults.
    if let Err(error) = parsed.selection.apply_for_mode(&mut effective, false) {
        return Err(fail(error));
    }

    let os = jaic::target::os_name(effective.os).to_string();
    let cpu = jaic::target::cpu_name(effective.cpu).to_string();
    let target = Target {
        os: os.clone(),
        cpu: cpu.clone(),
        mode: RunMode::of(args.check_only, args.interp),
    };

    if !args.interp && !bench && matches!(os.as_str(), "windows" | "linux" | "macos") {
        flags.insert(0, "-backtrace_on_crash".into()); // the only targets with a crash handler
    }

    if bench && !args.list && (args.interp || os == "wasm") {
        return Err(fail(
            "`jacket bench` measures native builds: drop `--interp` and `-os wasm`",
        ));
    }


    Ok(Configured {
        loaded,
        settings,
        runner,
        project_dir,
        test_paths,
        filter_expr,
        flags,
        os,
        cpu,
        target,
        on_board,
    })
}

/// What a run has once the compiler, the standard library and the test roots are found.
pub(super) struct Prepared {
    pub(super) toolchain: Toolchain,
    pub(super) prerequisites: prerequisites::Prerequisites,
    pub(super) stdlib: PathBuf,
    pub(super) roots: Vec<discover::Root>,
    pub(super) root_flags: Vec<Vec<String>>,
    /// The project's output folder, held for the run.
    pub(super) output: crate::output::Session,
    /// The run's builds: below this process's scratch folder.
    pub(super) work: PathBuf,
    pub(super) cross: bool,
    /// Why every test is skipped: a foreign target and no runner.
    pub(super) cross_skip: Option<String>,
}

/// Finds the compiler and the standard library, reads the test roots and opens the output
/// folder. `Err` is the exit code of a run that ends here.
pub(super) fn prepare(
    args: &TestArgs,
    cfg: &Configured,
    cwd: &Path,
    bench: bool,
    watched: &mut watch::Watched,
) -> Result<Prepared, ExitCode> {
    let Configured {
        loaded,
        settings,
        runner,
        project_dir,
        test_paths,
        flags,
        os,
        cpu,
        target,
        ..
    } = cfg;
    let config = loaded.as_ref().map(|l| &l.config.test);
    let Some(jaic) = tools::require(tools::JAIC, "jacket test") else {
        return Err(ExitCode::from(127));
    };
    let stdlib = match stdlib::stdlib_dir(&jaic, project_dir, cwd) {
        Ok(dir) => dir,
        Err(error) => return Err(fail(error)),
    };
    let prerequisites = prerequisites::Prerequisites::new(
        config.map_or(&[][..], |c| &c.setup),
        project_dir,
        &stdlib,
    );
    let mut doc_files = std::collections::BTreeSet::new();
    let deps = match deps_store::Store::open_shared(&jaic) {
        Ok(deps) => deps,
        Err(error) => return Err(fail(error)),
    };
    let toolchain = Toolchain {
        jaic: jaic.clone(),
        stdlib: stdlib.clone(),
        flags: flags.clone(),
        interp: args.interp,
        runner: runner.clone(),
        os: os.clone(),
        coverage: args.coverage,
        coverage_dir: None,
        check_only: args.check_only,
        deps,
        environment_flags: 0,
    };
    let cross = !args.interp && (os != host_os() || cpu != host_cpu());
    let cross_skip = (cross && toolchain.runner.is_empty())
        .then(|| format!("not built: {os} {cpu} needs `--runner <command>`"));

    // A target named on the command line is one the user wants the tests run on: with no runner
    // for it, fail now (as `jacket run` does) instead of building and skipping every test.
    if let (Some(name), Some(_)) = (&args.target, &cross_skip)
        && !args.list
        && !args.check_only
    {
        return Err(fail(format!(
            "`{name}` is not this machine's target ({os} {cpu}), so jacket cannot run the tests it builds\nhelp: name a runner with `--runner COMMAND` or `runner` under `[target.NAME]` in jacket.toml, or run with `--interp`"
        )));
    }

    let mut roots: Vec<discover::Root> = Vec::new();
    let ignore = loaded.as_ref().map_or_else(Vec::new, |l| {
        jacket_config::test_roots::ignore_patterns(&l.config)
    });

    if let Some(missing) = args.path.iter().find(|p| !cwd.join(p).exists()) {
        return Err(fail(format!("{} does not exist", missing.display())));
    }

    for dir in discover::roots(&args.path, test_paths, project_dir, cwd) {
        match discover::Root::read(
            dir,
            &stdlib,
            &jaic,
            &toolchain.flags,
            &mut doc_files,
            !bench,
            &discover::Scan {
                project: project_dir,
                ignore: &ignore,
            },
        ) {
            Ok(mut root) => {
                root.drop_excluded(target, &settings.needs);

                if !root.is_empty() {
                    roots.push(root);
                }
            }
            Err(error) => return Err(fail(error)),
        }
    }

    if roots.is_empty() {
        return Err(fail(format!(
            "no tests found in {}\nhelp: tests are `.jai` files in a `tests/` folder; `[test] paths` in jacket.toml names other folders or patterns such as `stdlib/**`",
            project_dir.display()
        )));
    }

    // The run's builds go in this process's scratch folder of the project's output folder.
    let output =
        match crate::output::Session::open(project_dir, loaded.as_ref().map(|l| &l.config), cwd) {
            Ok(output) => output,
            Err(error) => return Err(fail(error)),
        };
    let work = match output.scratch() {
        Ok(scratch) => scratch.join("test"),
        Err(error) => return Err(fail(error)),
    };
    let _ = std::fs::remove_dir_all(&work);
    let root_flags: Vec<_> = roots
        .iter()
        .map(|r| {
            let mut flags = build::root_flags(&r.dir, r.library, &toolchain.stdlib);

            for dir in r.modules.iter().filter_map(|m| m.import_dir.as_ref()) {
                flags.extend(["-import_dir".into(), build::path_text(dir)]);
            }

            flags
        })
        .collect();

    if args.watch {
        watched.set_folders(&roots, &toolchain.flags, &root_flags);
    }


    Ok(Prepared {
        toolchain,
        prerequisites,
        stdlib,
        roots,
        root_flags,
        output,
        work,
        cross,
        cross_skip,
    })
}

/// The tests a run keeps: built, filtered, narrowed by `--changed` and cut to its part.
pub(super) struct Chosen {
    pub(super) selected: Vec<Case>,
    /// `--changed` narrowed some cases to the ones a change can affect, so keeping none of them
    /// is a result, not a mistake.
    pub(super) narrowed: bool,
    /// Under `--check-only`, the roots whose tests this part checks.
    pub(super) owned: Option<std::collections::BTreeSet<usize>>,
    pub(super) built: Vec<Option<Built>>,
    pub(super) coverage: Option<coverage::Coverage>,
    /// The toolchain `--list` and `--check-only` discover with.
    pub(super) discovery_toolchain: Toolchain,
}

/// Builds the roots' tests and chooses the cases to run. `Err` is the exit code of a run that
/// ends here.
pub(super) fn choose(
    args: &TestArgs,
    cfg: &Configured,
    prep: &mut Prepared,
    cwd: &Path,
    bench: bool,
    only: Option<&std::collections::BTreeSet<PathBuf>>,
    watched: &mut watch::Watched,
) -> Result<Chosen, ExitCode> {
    let Configured {
        settings,
        project_dir,
        filter_expr,
        os,
        cpu,
        ..
    } = cfg;
    let Prepared {
        toolchain,
        prerequisites,
        roots,
        root_flags,
        output,
        work,
        cross,
        ..
    } = prep;
    let list = args.list;
    let coverage = match coverage_for(args, *cross, roots, toolchain, work, project_dir, output) {
        Ok(coverage) => coverage,
        Err(error) => {
            let _ = std::fs::remove_dir_all(&work);
            return Err(fail(error));
        }
    };

    // A filter that names files or modules leaves the other test files unbuilt, and their
    // setups unrun.
    if let Some(expr) = filter_expr {
        for root in roots.iter_mut() {
            let mut unit = std::mem::take(&mut root.unit);

            unit.retain(|file| super::expr_could_select(expr, file, root, cwd));
            root.unit = unit;

            let mut modules = std::mem::take(&mut root.modules);

            for module in &mut modules {
                module
                    .files
                    .retain(|file| super::expr_could_select(expr, file, root, cwd));
            }

            modules.retain(|module| !module.files.is_empty());
            root.modules = modules;
        }
    }

    let programs: Vec<_> = roots
        .iter()
        .flat_map(|root| {
            let beside = root.modules.iter().flat_map(|m| &m.files);

            root.unit
                .iter()
                .chain(beside)
                .chain(&root.golden)
                .filter(move |file| {
                    filter_expr
                        .as_ref()
                        .is_none_or(|expr| super::expr_could_select(expr, file, root, cwd))
                })
        })
        .cloned()
        .collect();

    if os == host_os()
        && cpu == host_cpu()
        && !bench
        && !args.check_only
        && !list
        && let Err(error) = link_probes(
            toolchain,
            prerequisites,
            &programs,
            args.allow_missing_prerequisites,
        )
    {
        let _ = std::fs::remove_dir_all(&work);
        return Err(fail(error));
    }

    if let Err(error) = prerequisites.prepare_for_build(&programs, args.allow_missing_prerequisites)
    {
        let _ = std::fs::remove_dir_all(&work);
        return Err(fail(error));
    }

    // A unit test file whose setup failed cannot be built: it is reported as skipped instead.
    for root in roots.iter_mut() {
        let mut kept = Vec::new();

        for file in std::mem::take(&mut root.unit) {
            match prerequisites.unavailable(&file) {
                Ok(Some(reason)) => root.unavailable.push((file, reason)),
                Ok(None) => kept.push(file),
                Err(error) => {
                    let _ = std::fs::remove_dir_all(&work);
                    return Err(fail(error));
                }
            }
        }

        root.unit = kept;
    }

    // Native compilation runs #run code and generators too. Their interpreter coverage belongs
    // in this report, alongside the blocks the built test programs execute later.
    let compile_coverage = coverage.as_ref().map(coverage::Coverage::run_dir);

    toolchain.coverage_dir.clone_from(&compile_coverage);
    // The host's flags cannot compile the tests of a module that only builds for another system,
    // and the interpreter cannot load that system's libraries, so a check of another target only
    // type-checks to find the tests.
    let listing = if list && args.list_target {
        Some(build::Listing::Target)
    } else if args.check_only && !list && (toolchain.os != host_os() || *cpu != host_cpu()) {
        Some(build::Listing::Check)
    } else if list || args.check_only {
        Some(build::Listing::Host)
    } else {
        None
    };
    let discovery_toolchain = toolchain.for_discovery(listing);
    let built = build_all(
        roots,
        root_flags,
        work,
        &discovery_toolchain,
        listing,
        bench,
        Workers {
            builds: settings.jobs.min(4),
            warm: settings.jobs,
        },
    );

    if let (Some(coverage), Some(dir)) = (&coverage, &compile_coverage) {
        coverage.collect_once(dir, None);
    }

    toolchain.coverage_dir = None;
    // Public host listings use their host graph; actual runs/checks use their selected target.
    let dependency_toolchain = if list {
        &discovery_toolchain
    } else {
        toolchain
    };
    let mut broken = false;
    let built: Vec<Option<Built>> = built
        .into_iter()
        .zip(roots.iter())
        .map(|(result, root)| match result {
            Ok(built) => built,
            Err(output) => {
                crate::status::error(format_args!(
                    "the tests in {} do not compile\n{output}",
                    root.dir.join("tests").display()
                ));
                broken = true;
                None
            }
        })
        .collect();

    if broken {
        let _ = std::fs::remove_dir_all(&work);
        return Err(ExitCode::from(2));
    }

    let cases = cases(roots, &built);

    if args.watch {
        watched.set_tests(cases.iter().map(|c| c.file.as_path()));
    }

    let in_expr = |case: &Case| {
        filter_expr
            .as_ref()
            .is_none_or(|expr| expr_selects(expr, case, &roots[case.root], cwd))
    };
    let (in_part, time_share) = match partition::parse(
        args.partition.as_deref(),
        args.partition_times.as_deref(),
        &args.partition_reserve,
    ) {
        Ok(split) => split,
        Err(error) => return Err(fail(error)),
    };
    let mut selected = Vec::new();

    for case in cases {
        if !kind_selected(case.kind, args, bench) {
            continue;
        }

        if !in_expr(&case)
            || only.is_some_and(|files| !files.contains(&watch::canonical(&case.file)))
        {
            continue;
        }

        if let Some(run_as) = select(&case, &args.filters, args.exact) {
            selected.push(Case {
                run_as,
                ..case
            });
        }
    }

    let narrowed = !args.changed.is_empty() && !selected.is_empty();

    if !args.changed.is_empty() {
        let ctx = deps::Context {
            roots,
            root_flags,
            work,
            toolchain: dependency_toolchain,
            bench,
            jobs: settings.jobs,
        };

        selected = match deps::narrow(selected, &args.changed, &ctx) {
            Ok(selected) => selected,
            Err(error) => {
                let _ = std::fs::remove_dir_all(&work);
                return Err(fail(error));
            }
        };
    }

    // `--check-only` checks each root once across the parts of a split: in the part that keeps
    // the root's first test, not in every part that keeps any of its tests.
    let owned = args.check_only.then(|| {
        let kept = keep_part(selected.clone(), in_part.as_deref(), time_share.as_ref());

        checked_roots(&selected, &kept)
    });

    selected = keep_part(selected, in_part.as_deref(), time_share.as_ref());


    Ok(Chosen {
        selected,
        narrowed,
        owned,
        built,
        coverage,
        discovery_toolchain,
    })
}
