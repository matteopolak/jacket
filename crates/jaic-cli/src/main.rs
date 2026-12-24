//! `jaic` command line: `jaic [options] file.jai [options] [+Plugin ...] [- metaprogram args] [-- program args]`.
#![forbid(unsafe_code)]
use std::process::ExitCode;

use jaic_cli_args::cli::Cli;
use jaic_cli_args::options::Request;

use self::parse::{color_choice, parse, report_cli_error};
use self::run::run;
use self::usage::usage_text;

/// The allocator under the counter. With the `move-realloc` feature it moves a block at every
/// `realloc` once `JAIC_MOVE_REALLOC` is set (`jaic::move_alloc`); without it, nothing is added.
#[cfg(feature = "move-realloc")]
type Wrapped<A> = jaic::move_alloc::MoveOnRealloc<A>;
#[cfg(not(feature = "move-realloc"))]
type Wrapped<A> = A;

#[cfg(feature = "move-realloc")]
const fn wrap<A>(allocator: A) -> Wrapped<A> {
    jaic::move_alloc::MoveOnRealloc(allocator)
}

#[cfg(not(feature = "move-realloc"))]
const fn wrap<A>(allocator: A) -> Wrapped<A> {
    allocator
}

/// Every Rust allocation goes through the counter that enforces `JAIC_MEMORY_LIMIT`; unarmed it
/// costs one relaxed load per call. The `mimalloc` feature (on in every LLVM build) puts mimalloc under it.
#[cfg(not(feature = "mimalloc"))]
#[global_allocator]
static ALLOCATOR: jaic::memory_limit::CountingAllocator<Wrapped<std::alloc::System>> =
    jaic::memory_limit::CountingAllocator(wrap(std::alloc::System));

#[cfg(feature = "mimalloc")]
#[global_allocator]
static ALLOCATOR: jaic::memory_limit::CountingAllocator<Wrapped<mimalloc::MiMalloc>> =
    jaic::memory_limit::CountingAllocator(wrap(mimalloc::MiMalloc));

// What jaic prints to stderr takes the build status line down first (`jaic::progress`).
macro_rules! eprintln {
    ($($arg:tt)*) => {{
        jaic::progress::before_output();
        ::std::eprintln!($($arg)*)
    }};
}

macro_rules! eprint {
    ($($arg:tt)*) => {{
        jaic::progress::before_output();
        ::std::eprint!($($arg)*)
    }};
}

mod crash_runtime;
mod timing_summary;

/// Where the wall time went. A build shows a row per phase as it finishes (`timing_summary`);
/// `-timings_raw` prints one machine-readable line per phase when the command ends.
mod timings {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use jaic::memory_limit::{Tally, tally};

    /// `-timings_raw`: the phases are recorded and printed as `jaic-*` lines.
    static ENABLED: AtomicBool = AtomicBool::new(false);

    /// What earlier phases already took out of later rows.
    static TRACKER: Mutex<crate::timing_summary::Tracker> =
        Mutex::new(crate::timing_summary::Tracker::new());

    /// The time of the phases that ran inside each phase still open, so a row shows only its own.
    static NESTED: Mutex<Vec<f64>> = Mutex::new(Vec::new());
    /// When the front end began, to tell how long a build program took to compile before it ran.
    static FRONT_END_START: Mutex<Option<Instant>> = Mutex::new(None);

    /// The build program's file name, once a build program made workspaces.
    static SCRIPT: Mutex<Option<String>> = Mutex::new(None);

    /// Workspaces a build program created.
    static WORKSPACES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    /// Phases in first-seen order; a phase that runs more than once (one backend call per
    /// workspace) accumulates.
    static PHASES: Mutex<Vec<Phase>> = Mutex::new(Vec::new());
    /// The functions and IR instructions of the top-level program handed to the backend.
    static CODEGEN_INPUT: Mutex<Option<(usize, usize)>> = Mutex::new(None);

    /// The time code generation spent per stage, over every backend call.
    #[cfg(feature = "llvm")]
    static CODEGEN_STAGES: Mutex<jaic_native::stages::Totals> = Mutex::new(
        [jaic_native::stages::StageTime {
            span: 0.0,
            summed: 0.0,
            calls: 0,
        }; 4],
    );

    /// Gives the allocation profile back the phase that was open before, after printing what the
    /// phase that ends left live.
    struct Restore(&'static str);

    impl Drop for Restore {
        fn drop(&mut self) {
            if jaic::alloc_profile::enabled() {
                let [rss, peak, anon, file] = jaic::alloc_profile::resident_kib();

                eprintln!(
                    "jaic-mem: {} live {} rss_kib {rss} peak_rss_kib {peak} anon_kib {anon} file_kib {file}",
                    jaic::alloc_profile::set_phase(self.0),
                    jaic::alloc_profile::live()
                );
            }
        }
    }

    struct Phase {
        name: &'static str,
        time: Duration,
        calls: u32,
        /// What Rust code allocated during the phase, workers' included.
        allocated: Tally,
    }

    pub(crate) fn enable() {
        ENABLED.store(true, Ordering::Relaxed);
        jaic::memory_limit::count_allocations(true);
        #[cfg(feature = "llvm")]
        jaic_native::slow::track();
    }

    /// What the build status line calls `phase`.
    fn progress_phase(phase: &str) -> Option<jaic::progress::Phase> {
        use jaic::progress::Phase;

        match phase {
            "front end" | "workspaces" => Some(Phase::Checking),
            "prepare output" | "codegen" => Some(Phase::Generating),
            "link" | "debug info" => Some(Phase::Linking),
            "run" => Some(Phase::Program),
            _ => None,
        }
    }

    /// Record what the backend is given to write: `program`'s functions and IR instructions.
    pub(crate) fn codegen_input(program: &jaic::ir::Program) {
        if !ENABLED.load(Ordering::Relaxed) {
            return;
        }

        let funcs = program.funcs.iter().flatten();
        let instructions = funcs
            .clone()
            .flat_map(|f| &f.blocks)
            .map(|b| b.insts.len() + 1)
            .sum();

        *CODEGEN_INPUT.lock().unwrap() = Some((funcs.count(), instructions));
    }

    /// Add what the backend call that just finished spent per stage (`jaic_native::stages`).
    #[cfg(feature = "llvm")]
    pub(crate) fn codegen_stages() {
        let taken = jaic_native::stages::take();

        if !ENABLED.load(Ordering::Relaxed) && !jaic::progress::shown() {
            return;
        }

        for (total, stage) in CODEGEN_STAGES.lock().unwrap().iter_mut().zip(taken) {
            total.span += stage.span;
            total.summed += stage.summed;
            total.calls += stage.calls;
        }
    }

    /// Tell the rows how many workspaces the build program created, so the front end is named
    /// for what it is.
    pub(crate) fn set_script(path: &std::path::Path) {
        *SCRIPT.lock().unwrap() = path.file_name().map(|n| n.to_string_lossy().into_owned());
    }

    pub(crate) fn set_workspaces(count: usize) {
        WORKSPACES.store(count, Ordering::Relaxed);
    }

    /// Run `f`, adding its wall time to `phase`, show `phase` on the build status line and print
    /// its rows when it finishes.
    pub(crate) fn time<T>(phase: &'static str, f: impl FnOnce() -> T) -> T {
        let _shown = progress_phase(phase).map(jaic::progress::enter);
        let rows = jaic::progress::shown();
        let raw = ENABLED.load(Ordering::Relaxed);
        let _restore = Restore(jaic::alloc_profile::set_phase(phase));

        if jaic::alloc_profile::enabled() {
            eprintln!(
                "jaic-mem: enter {phase} live {}",
                jaic::alloc_profile::live()
            );
        }

        if !raw && !rows {
            return f();
        }

        NESTED.lock().unwrap().push(0.0);
        let (start, before) = (Instant::now(), tally());

        if phase == "front end" {
            *FRONT_END_START.lock().unwrap() = Some(start);
        }

        let result = f();
        let (elapsed, allocated) = (start.elapsed(), tally().since(before));
        let inside = {
            let mut open = NESTED.lock().unwrap();
            let inside = open.pop().unwrap_or(0.0);

            if let Some(parent) = open.last_mut() {
                *parent += elapsed.as_secs_f64();
            }

            inside
        };

        if rows {
            show(phase, (elapsed.as_secs_f64() - inside).max(0.0));
        }

        if !raw {
            return result;
        }

        let mut phases = PHASES.lock().unwrap();

        match phases.iter_mut().find(|p| p.name == phase) {
            Some(p) => {
                p.time += elapsed;
                p.calls += 1;
                p.allocated.allocations += allocated.allocations;
                p.allocated.bytes += allocated.bytes;
            }
            None => phases.push(Phase {
                name: phase,
                time: elapsed,
                calls: 1,
                allocated,
            }),
        }

        result
    }

    /// The code generation stages since the last row, as CPU time.
    #[cfg(feature = "llvm")]
    fn stages_since_last_row() -> Vec<crate::timing_summary::StageCpu> {
        static SHOWN: Mutex<[f64; 4]> = Mutex::new([0.0; 4]);

        let totals = CODEGEN_STAGES.lock().unwrap();
        let mut shown = SHOWN.lock().unwrap();

        jaic_native::stages::Stage::ALL
            .iter()
            .zip(totals.iter())
            .zip(shown.iter_mut())
            .map(|((stage, total), before)| {
                let summed = total.summed - *before;

                *before = total.summed;
                crate::timing_summary::StageCpu {
                    name: stage.name(),
                    summed,
                }
            })
            .collect()
    }

    #[cfg(not(feature = "llvm"))]
    fn stages_since_last_row() -> Vec<crate::timing_summary::StageCpu> {
        Vec::new()
    }

    /// Print the rows of `phase`, which took `seconds`.
    fn show(phase: &str, seconds: f64) {
        use jaic::progress::Line;

        use crate::timing_summary::Context;

        let stages = if phase == "codegen" {
            stages_since_last_row()
        } else {
            Vec::new()
        };
        let ctx = Context {
            interp_total: jaic::interp::compile_time_spent().0.as_secs_f64(),
            workspaces: WORKSPACES.load(Ordering::Relaxed),
            workspace_times: jaic::progress::workspace_times(),
            programs: jaic::progress::programs::runs(),
            script: SCRIPT.lock().unwrap().clone(),
            script_compile: jaic::progress::programs::first_compile_time_run()
                .zip(*FRONT_END_START.lock().unwrap())
                .map(|(ran, began)| ran.saturating_duration_since(began).as_secs_f64()),
            backend: jaic::progress::tool_note("backend"),
            linker: jaic::progress::tool_note("linker"),
            threads: std::thread::available_parallelism().map_or(1, usize::from),
            stages,
        };

        for row in TRACKER.lock().unwrap().finished(phase, seconds, &ctx) {
            match row {
                Line::Phase {
                    label,
                    seconds,
                    note,
                } => jaic::progress::phase_row(&label, seconds, note),
                Line::Detail {
                    label,
                    seconds,
                } => jaic::progress::detail_row(&label, seconds),
                Line::Member {
                    group,
                    tag,
                    label,
                    seconds,
                    note,
                } => jaic::progress::member_row(&group, &tag, &label, seconds, note),
                Line::Info {
                    label,
                    value,
                } => jaic::progress::note(&label, &value),
            }
        }
    }

    /// With `-timings_raw`, the lines [`report_raw`] writes.
    pub(crate) fn report() {
        if ENABLED.load(Ordering::Relaxed) {
            report_raw();
        }

        eprint!("{}", jaic::alloc_profile::report());
    }

    /// One `jaic-timing: <phase> <seconds> <calls>` line per phase (`tools/bench` parses them),
    /// then `interp`: the time compile-time code ran, without the compiling it waited for, which
    /// overlaps `front end`. Then one
    /// `jaic-alloc: <phase> <allocations> <bytes>` line per phase: the blocks Rust code
    /// requested during it (phases nest, so `total` holds the others), then `bodies`: what lowering
    /// procedure bodies took of `front end`, then `units`: what declaring the files of modules took of it. Then, for a build, `jaic-codegen-input: <functions>
    /// <instructions>`: the IR the backend wrote (each block's terminator counts as an instruction),
    /// and one `jaic-codegen-stage: <stage> <span seconds> <summed seconds> <calls>` line per
    /// stage of code generation that ran (`jaic_native::stages`). Then one `jaic-stat: <name> <count>` line per count of repeated front-end work (`jaic::stats`). Last, up to five `jaic-slow-function: <seconds> <instructions> <name>` lines: the functions
    /// `direct` or Cranelift took longest on.
    fn report_raw() {
        let phases = PHASES.lock().unwrap();

        for p in phases.iter() {
            eprintln!(
                "jaic-timing: {} {:.6} {}",
                p.name,
                p.time.as_secs_f64(),
                p.calls
            );
        }

        let (interp, calls) = jaic::interp::compile_time_spent();

        eprintln!("jaic-timing: interp {:.6} {calls}", interp.as_secs_f64());

        for p in phases.iter() {
            eprintln!(
                "jaic-alloc: {} {} {}",
                p.name, p.allocated.allocations, p.allocated.bytes
            );
        }

        if let Some((functions, instructions)) = *CODEGEN_INPUT.lock().unwrap() {
            eprintln!("jaic-codegen-input: {functions} {instructions}");
        }

        #[cfg(feature = "llvm")]
        for (stage, time) in jaic_native::stages::Stage::ALL
            .iter()
            .zip(CODEGEN_STAGES.lock().unwrap().iter())
            .filter(|(_, time)| time.calls > 0)
        {
            eprintln!(
                "jaic-codegen-stage: {} {:.6} {:.6} {}",
                stage.name(),
                time.span,
                time.summed,
                time.calls
            );
        }

        // The functions that took the backend longest, whichever one compiled them.
        #[cfg(feature = "llvm")]
        for f in jaic_native::slow::slowest() {
            eprintln!(
                "jaic-slow-function: {:.6} {} {}",
                f.seconds, f.instructions, f.name
            );
        }

        for (name, count) in jaic::stats::all() {
            eprintln!("jaic-stat: {name} {count}");
        }

        let bodies = jaic::memory_limit::body_tally();

        eprintln!("jaic-alloc: bodies {} {}", bodies.allocations, bodies.bytes);

        let units = jaic::memory_limit::units_tally();

        eprintln!("jaic-alloc: units {} {}", units.allocations, units.bytes);
    }
}

mod backend;
mod leak;
mod missing_main;
mod native_paths;
mod parse;
mod run;
mod usage;
mod warnings;

/// Whether text on standard output is coloured, by the rules diagnostics use on standard error.
fn stdout_color(choice: jaic::render::ColorChoice) -> bool {
    use std::io::IsTerminal;
    jaic::render::detect_with(
        choice,
        std::io::stdout().is_terminal(),
        jacket_config::env::lookup,
    )
    .color
}

/// Where the documentation commands look for modules. No project is read for the library: the
/// flags name every folder.
fn doc_inputs(shared: &jaic_cli_args::shared::SharedFlags) -> jaic::project::ProgramInputs {
    let mut inputs = jaic::project::ProgramInputs {
        configured: Vec::new(),
        extra: Vec::new(),
        packages: Vec::new(),
        bindings: jacket_config::bindings::Roots::default(),
        stdlib: jaic::paths::default_stdlib_dir(),
    };

    shared.add_roots(&mut inputs);
    inputs
}

fn main() -> ExitCode {
    #[cfg(all(feature = "llvm", feature = "mimalloc"))]
    jaic_native::fix_malloc_zone_for_fork();
    install_panic_hook();

    #[cfg(feature = "move-realloc")]
    if let Some(skipped) = jacket_config::env::MOVE_REALLOC.os() {
        jaic::move_alloc::enable_after(skipped.to_str().and_then(|n| n.parse().ok()).unwrap_or(0));
    }

    // Read as the OS gave them: linker arguments and paths need not be UTF-8.
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    // Colour and layout first, so even command-line mistakes use them.
    let color = color_choice(&args);

    jaic::render::init(color);

    if let Err(message) = jaic::memory_limit::arm_from_env() {
        eprint!(
            "{}",
            jaic::render::Report::new(jaic::diagnostics::Code::MemoryLimit, message).render()
        );
        return ExitCode::from(2);
    }

    let cli = match parse(&args) {
        Ok(Request::Compile(cli)) => *cli,
        Ok(Request::Help) => {
            jaic::stdout::write_or_exit(&format!("{}\n", usage_text(stdout_color(color))), 1);
            return ExitCode::SUCCESS;
        }
        Ok(Request::Completions(shell)) => {
            jaic::stdout::write_or_exit(&<Cli as argdef::Args>::spec().completions(shell), 1);
            return ExitCode::SUCCESS;
        }
        Ok(Request::Version) => {
            jaic::stdout::write_or_exit(concat!("jaic ", env!("CARGO_PKG_VERSION"), "\n"), 1);
            return ExitCode::SUCCESS;
        }
        Ok(Request::Stdlib) => {
            let stdlib = jaic::paths::default_stdlib_dir();

            if let Some(message) = jaic::missing_stdlib(&stdlib) {
                parse::print_error(&message);
                return ExitCode::from(1);
            }

            jaic::stdout::write_or_exit(&format!("{}\n", stdlib.display()), 1);

            return ExitCode::SUCCESS;
        }
        Ok(Request::DocComments(dir, shared)) => {
            let inputs = doc_inputs(&shared);
            let docs = jaic::doc_comments::library_docs(
                std::path::Path::new(&dir),
                &inputs.stdlib,
                &jaic::doc_inserts::library_dirs(&inputs),
            );

            jaic::stdout::write_or_exit(&jaic::doc_comments::records(&docs), 1);

            return ExitCode::SUCCESS;
        }
        Ok(Request::DocGaps(dir, shared)) => {
            let inputs = doc_inputs(&shared);
            let gaps = jaic::doc_comments::gaps(
                std::path::Path::new(&dir),
                &inputs.stdlib,
                &jaic::doc_inserts::library_dirs(&inputs),
            );

            jaic::stdout::write_or_exit(&jaic::doc_comments::gap_records(&gaps), 1);

            return ExitCode::SUCCESS;
        }
        Ok(Request::DocModel(dir, shared)) => {
            let inputs = doc_inputs(&shared);

            jaic::stdout::write_or_exit(
                &jaic::doc_inserts::model_json(std::path::Path::new(&dir), &inputs),
                1,
            );

            return ExitCode::SUCCESS;
        }
        Ok(Request::Procedures(dirs, os, cpu)) => {
            let (host_os, host_cpu) = jaic::sema::compiler_host();
            let dirs: Vec<std::path::PathBuf> = std::env::split_paths(&dirs).collect();
            let found = jaic::procedures::library_procedures(
                &dirs,
                &[jaic::paths::default_stdlib_dir()],
                os.unwrap_or(host_os),
                cpu.unwrap_or(host_cpu),
            );

            jaic::stdout::write_or_exit(&jaic::procedures::records(&found), 1);

            let tests = jaic::procedures::test_procedures(
                &dirs,
                os.unwrap_or(host_os),
                cpu.unwrap_or(host_cpu),
            );

            jaic::stdout::write_or_exit(&jaic::procedures::test_records(&tests), 1);

            return ExitCode::SUCCESS;
        }
        Err(error) => return report_cli_error(error),
    };

    if cli.msvc_format {
        jaic::render::set_style(jaic::render::Style {
            layout: jaic::render::Layout::Msvc,
            color: false,
        });
    }

    jaic_toolchain::overrides::set_flags(
        cli.linker.as_deref(),
        cli.sysroot.as_deref(),
        cli.compiler_rt.as_deref(),
    );

    // Deeply recursive programs and checking need a large stack.
    // On macOS the main thread stays free to run the program's foreign calls (AppKit only
    // works there); see `jaic::interp::main_thread`.
    #[cfg(target_os = "macos")]
    {
        jaic::interp::main_thread::serve(1 << 30, move || run(cli)).unwrap_or(ExitCode::from(101))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let (done, code) = std::sync::mpsc::channel();
        let worker = std::thread::Builder::new()
            .stack_size(1 << 30)
            .spawn(move || {
                let _ = done.send(run(cli));

                // The process exits now. A thread that ends has its heap swept first.
                loop {
                    std::thread::park();
                }
            });

        // A panic ends the thread without a code.
        worker
            .ok()
            .and_then(|_| code.recv().ok())
            .unwrap_or(ExitCode::from(101))
    }
}

/// A panic is a bug in jaic, not in the program: say so, and how to report it, instead of
/// Rust's bare panic message. The exit status stays 101.
fn install_panic_hook() {
    let default = std::panic::take_hook();

    std::panic::set_hook(Box::new(move |info| {
        // What the program wrote comes out first, and the report goes to the real terminal.
        jaic::progress::release();

        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(std::string::ToString::to_string)
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown panic".into());
        let at = info
            .location()
            .map_or_default(|l| format!(" (at {}:{})", l.file(), l.line()));
        let report = jaic::render::Report::new(
            jaic::diagnostics::Code::InternalError,
            format!("internal compiler error: {message}"),
        )
        .note(format!("this is a bug in jaic{at}, not in your program"))
        .help(format!(
            "please report it at {}/issues with the program that triggers it; set RUST_BACKTRACE=1 for a backtrace",
            env!("CARGO_PKG_REPOSITORY")
        ));

        eprint!("{}", report.render());

        if jacket_config::env::RUST_BACKTRACE.os().is_some() {
            default(info);
        }
    }));
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};

    use argdef::Args;
    #[cfg(feature = "llvm")]
    use jaic::build::BuildSettings;
    #[cfg(feature = "llvm")]
    use jaic::sema::Options;
    #[cfg(feature = "llvm")]
    use jaic::target::Target;
    use jaic::target::{TargetCpu, TargetOs};
    use jaic_cli_args::cli::{Cli, Flavor, Mode, Plugin};
    use jaic_cli_args::options::CliError;

    use super::*;
    #[cfg(feature = "llvm")]
    use crate::backend::native_backend;
    use crate::run::disable_check_bindings;

    fn triple(args: &[&str], host_os: TargetOs, host_cpu: TargetCpu) -> Option<String> {
        let mut argv = vec![OsString::from("main.jai")];

        argv.extend(args.iter().map(OsString::from));
        // Unfinished: `finish` checks the target against the real host, not this one.
        let cli = Cli::parse(&argv).unwrap_or_else(|_| panic!("invalid command line {argv:?}"));

        cli.build_target_from(host_os, host_cpu)
            .expect("a target")
            .map(|target| target.to_string())
    }

    fn args(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    fn cli(words: &[&str]) -> Cli {
        match parse(&args(words)) {
            Ok(Request::Compile(cli)) => *cli,
            Ok(_) => panic!("{words:?} asked for help or the version"),
            Err(e) => panic!("{words:?}: {} {:?}", e.message, e.help),
        }
    }

    fn error(words: &[&str]) -> CliError {
        match parse(&args(words)) {
            Err(e) => e,
            Ok(_) => panic!("{words:?} should be a command-line mistake"),
        }
    }

    #[cfg(unix)]
    #[test]
    fn linker_arguments_and_paths_keep_bytes_that_are_not_utf8() {
        use std::os::unix::ffi::{OsStrExt, OsStringExt};
        let bytes = |b: &[u8]| OsString::from_vec(b.to_vec());
        let argv = vec![
            "a.jai".into(),
            "-link_arg".into(),
            bytes(b"-L/lib/\xff"),
            bytes(b"-link_arg=/x/\xfe.a"),
            "-sysroot".into(),
            bytes(b"/root/\xfd"),
        ];
        let Ok(Request::Compile(c)) = parse(&argv) else {
            panic!("rejected {argv:?}");
        };

        assert_eq!(c.link_args[0].as_bytes(), b"-L/lib/\xff");
        assert_eq!(c.link_args[1].as_bytes(), b"/x/\xfe.a");
        assert_eq!(c.sysroot.unwrap().as_os_str().as_bytes(), b"/root/\xfd");
        // Anywhere else, an argument that is not UTF-8 is a mistake, not a crash.
        let Err(error) = parse(&[bytes(b"\xff.jai")]) else {
            panic!("a file name that is not UTF-8 was accepted");
        };

        assert!(
            error.message.contains("not valid UTF-8"),
            "{}",
            error.message
        );
    }

    #[test]
    fn the_mode_is_an_option_and_the_file_may_come_anywhere() {
        assert!(cli(&["a.jai"]).mode == Mode::Build);
        assert!(cli(&["a.jai", "-check"]).mode == Mode::Check);
        let interp = cli(&["-interp", "a.jai", "-no_dce"]);

        assert!(interp.mode == Mode::Interp);
        assert_eq!(interp.file, "a.jai");
        assert!(parse(&args(&["a.jai", "-check", "-interp"])).is_err());
        assert!(error(&["a.jai", "b.jai"]).message.contains("one file"));
    }

    #[test]
    fn dashes_split_metaprogram_and_program_arguments() {
        let c = cli(&["a.jai", "-interp", "-", "m1", "m2", "--", "p1"]);

        assert_eq!(c.command_line, ["m1", "m2"]);
        assert_eq!(c.program_args, ["a.jai", "p1"]);
        let c = cli(&["a.jai", "-", "-release", "-x"]);

        assert_eq!(c.command_line, ["-release", "-x"]);
        assert!(
            error(&["a.jai", "--", "p"])
                .message
                .contains("only `-interp`")
        );
    }

    #[test]
    fn plugins_take_the_arguments_up_to_the_next_plugin() {
        let c = cli(&[
            "a.jai",
            "-I",
            "d",
            "+One",
            "-x",
            "1",
            "+Two(A=1)",
            "-",
            "meta",
        ]);

        assert_eq!(c.shared.imports, [PathBuf::from("d")]);
        assert_eq!(c.plugins.len(), 2);
        assert_eq!(c.plugins[0].module, "One");
        assert_eq!(c.plugins[0].options, ["-x", "1"]);
        assert_eq!(c.plugins[1].module, "Two");
        assert_eq!(c.plugins[1].import_parameters(), "(A=1)");
        assert!(c.plugins[1].options.is_empty());
        assert_eq!(c.command_line, ["meta"]);
        // `-interp` runs the program the plugins compile.
        assert!(cli(&["a.jai", "-interp", "+One"]).mode == Mode::Interp);
        // Before the first plugin an unknown option is jaic's mistake.
        assert!(
            error(&["a.jai", "-bogus", "+One"])
                .message
                .contains("unknown option")
        );
    }

    #[test]
    fn unicode_file_names_are_not_attached_level_flags() {
        let parsed = cli(&["名.jai", "-check"]);

        assert_eq!(parsed.file, "名.jai");
        assert!(parsed.mode == Mode::Check);
    }

    #[test]
    fn inspected_missing_values_keep_the_compiler_diagnostic() {
        for option in [
            "-exe",
            "-output_path",
            "-intermediate_path",
            "-threads",
            "-D",
            "-add",
            "-os",
            "-cpu",
            "-target",
        ] {
            let words = ["main.jai", option];
            let parsed =
                jaic_cli_args::arguments::target_flags(&words.map(String::from)).unwrap_err();

            assert_eq!(parsed, error(&words).message, "{option}");
        }
    }

    #[test]
    fn modules_folder_then_import_dirs_then_stdlib() {
        let c = cli(&["a.jai", "-import_dir", "/p/vendor", "-I", "/p/more"]);
        let options =
            crate::run::compiler_options(&c, Path::new("/std"), Path::new("/p/app/a.jai"))
                .unwrap_or_else(|_| panic!("options"));

        assert_eq!(
            options.import_paths,
            ["/p/app/modules", "/p/vendor", "/p/more", "/std"].map(PathBuf::from)
        );
    }

    #[test]
    fn zero_codegen_units_is_automatic_under_every_backend() {
        let c = cli(&["a.jai", "-codegen_units", "0"]);

        assert_eq!(c.tuning.codegen_units, None);
        // Automatic asks nothing of `direct`, which refuses a number of units.
        let c = cli(&["a.jai", "-codegen_units", "0", "-backend", "direct"]);

        assert_eq!(c.tuning.codegen_units, None);
    }

    #[test]
    fn no_check_bindings_reaches_only_the_standard_librarys_check() {
        let stdlib = test_support::repo::stdlib();
        let own = std::env::temp_dir().join(format!("jaic-check-{}", std::process::id()));

        std::fs::create_dir_all(own.join("modules/Check")).unwrap();
        std::fs::write(own.join("modules/Check/module.jai"), "").unwrap();
        let mut options = jaic::sema::Options::host();

        options.import_paths = vec![stdlib.clone()];
        let mut c = cli(&["a.jai", "+Check"]);

        disable_check_bindings(&mut c, &options, &stdlib);
        assert_eq!(c.plugins[0].import_parameters(), "(CHECK_BINDINGS=false)");
        // A module of that name found first elsewhere is somebody else's, not the library's.
        options.import_paths = vec![own.join("modules"), stdlib.clone()];
        let mut c = cli(&["a.jai", "+Check"]);

        disable_check_bindings(&mut c, &options, &stdlib);
        assert_eq!(c.plugins[0].import_parameters(), "");
        std::fs::remove_dir_all(own).unwrap();
    }

    #[test]
    fn default_plugin_parameters_do_not_override_explicit_ones() {
        let mut bare = Plugin::parse("Check");

        bare.default_parameter("CHECK_BINDINGS", "false");
        assert_eq!(bare.import_parameters(), "(CHECK_BINDINGS=false)");
        let mut other = Plugin::parse("Check(A=1)");

        other.default_parameter("CHECK_BINDINGS", "false");
        assert_eq!(other.import_parameters(), "(A=1,CHECK_BINDINGS=false)");
        let mut set = Plugin::parse("Check(CHECK_BINDINGS=true)");

        set.default_parameter("CHECK_BINDINGS", "false");
        assert_eq!(set.import_parameters(), "(CHECK_BINDINGS=true)");
    }

    #[test]
    fn optimized_is_a_flavor_that_takes_no_value() {
        assert!(cli(&["a.jai", "-o"]).flavor == Some(Flavor::Optimized));
        assert!(cli(&["-od", "a.jai"]).flavor == Some(Flavor::OptimizedDebug));
        assert!(cli(&["-o", "a.jai"]).flavor == Some(Flavor::Optimized));
        assert!(
            error(&["a.jai", "-o", "-very_debug"])
                .message
                .contains("flavor")
        );
        let c = cli(&["a.jai", "-exe", "build/app.exe", "-output_path", "out"]);

        assert_eq!(c.exe.as_deref(), Some("build/app.exe"));
        assert_eq!(c.output_path, Some(PathBuf::from("out")));
        assert_eq!(
            cli(&["a.jai", "-intermediate_path", "objects"]).intermediate_path,
            Some(PathBuf::from("objects"))
        );
    }

    #[test]
    fn add_and_run_become_source_text() {
        let c = cli(&["a.jai", "-add", "x :: 1;", "-run", "f()", "-run", "g();"]);
        let text = c.added_sources();

        assert_eq!(text[0], "x :: 1;");
        assert_eq!(text[1], "#run {\nf()\n;\n};\n");
        assert_eq!(text[2], "#run {\ng();\n};\n");
    }

    #[test]
    fn windows_cross_builds_default_to_x64_mingw() {
        let mac = (TargetOs::MacOS, TargetCpu::Arm64);

        assert_eq!(
            triple(&["-os", "windows"], mac.0, mac.1).as_deref(),
            Some("x86_64-pc-windows-gnu")
        );
        assert_eq!(
            triple(&["-os", "windows", "-cpu", "arm64"], mac.0, mac.1).as_deref(),
            Some("aarch64-pc-windows-gnu")
        );
        assert_eq!(triple(&[], mac.0, mac.1), None);
    }

    /// A `-target` that names no target ends the command line, so no step builds for the host
    /// in its place.
    #[test]
    fn a_target_that_does_not_parse_is_a_command_line_mistake() {
        let reason = Target::parse("nonsense-cpu-os").unwrap_err();
        let mistake = error(&["main.jai", "-target", "nonsense-cpu-os"]);

        assert!(reason.starts_with(&mistake.message), "{}", mistake.message);
        assert_eq!(
            cli(&["main.jai", "-target", "aarch64-unknown-linux-gnu"]).build_for,
            Some(Target::parse("aarch64-unknown-linux-gnu").unwrap())
        );
        assert_eq!(cli(&["main.jai"]).build_for, None);
    }

    #[cfg(feature = "llvm")]
    #[test]
    fn workspace_backend_target_preserves_explicit_overrides_and_rejects_invalid_cpu() {
        let backend = native_backend(&cli(&["main.jai"]), None);
        let mut settings = BuildSettings {
            os: Some(TargetOs::Linux),
            cpu: Some(TargetCpu::X64),
            llvm_target: Some("x86_64-unknown-linux-musl".parse().unwrap()),
            ..BuildSettings::default()
        };

        assert_eq!(
            backend.workspace_target(&settings).unwrap(),
            Some("x86_64-unknown-linux-musl".parse().unwrap())
        );
        let explicit = native_backend(
            &cli(&["main.jai", "-target", "aarch64-unknown-linux-gnu"]),
            None,
        );

        assert_eq!(
            explicit.workspace_target(&settings).unwrap(),
            Some("aarch64-unknown-linux-gnu".parse().unwrap())
        );

        let host = Options::host();
        let os = jaic::target::os_name(host.os);
        let cpu = jaic::target::cpu_name(host.cpu);
        let explicit_host = native_backend(&cli(&["main.jai", "-os", os, "-cpu", cpu]), None);

        assert_eq!(
            explicit_host.workspace_target(&settings).unwrap(),
            explicit_host.target
        );

        settings.llvm_target = None;
        settings.cpu = Some(TargetCpu::Wasm);
        assert!(
            backend
                .workspace_target(&settings)
                .unwrap_err()
                .contains("native workspace OS")
        );
        settings.os = Some(TargetOs::Wasm);
        assert_eq!(
            backend.workspace_target(&settings).unwrap(),
            Some(Target::wasm_module())
        );
    }

    #[cfg(feature = "llvm")]
    #[test]
    fn output_file_has_the_extension_the_target_writes() {
        use jaic::build::{OutputBackend, OutputType};

        let backend = native_backend(&cli(&["main.jai"]), None);
        let named = |os, cpu, kind, append: bool| {
            let settings = BuildSettings {
                os: Some(os),
                cpu: Some(cpu),
                output_type: kind,
                append_extension: append,
                ..BuildSettings::default()
            };

            backend
                .output_file(&settings, Path::new("out/21.3_prog"))
                .unwrap()
        };
        let exe = OutputType::Executable;

        assert_eq!(
            named(TargetOs::Windows, TargetCpu::X64, exe, true),
            Path::new("out/21.3_prog.exe")
        );
        assert_eq!(
            named(
                TargetOs::Windows,
                TargetCpu::X64,
                OutputType::DynamicLibrary,
                true
            ),
            Path::new("out/21.3_prog.dll")
        );
        assert_eq!(
            named(
                TargetOs::Windows,
                TargetCpu::X64,
                OutputType::StaticLibrary,
                true
            ),
            Path::new("out/21.3_prog.lib")
        );
        assert_eq!(
            named(TargetOs::Windows, TargetCpu::X64, exe, false),
            Path::new("out/21.3_prog")
        );
        assert_eq!(
            named(
                TargetOs::Windows,
                TargetCpu::X64,
                OutputType::ObjectFile,
                true
            ),
            Path::new("out/21.3_prog")
        );
        assert_eq!(
            named(TargetOs::Linux, TargetCpu::X64, exe, true),
            Path::new("out/21.3_prog")
        );
        assert_eq!(
            named(TargetOs::Wasm, TargetCpu::Wasm, exe, true),
            Path::new("out/21.3_prog.wasm")
        );
    }

    #[test]
    fn windows_hosts_build_for_themselves_or_the_other_cpu_with_msvc() {
        let arm = (TargetOs::Windows, TargetCpu::Arm64);

        assert_eq!(triple(&["-os", "windows"], arm.0, arm.1), None);
        assert_eq!(
            triple(&["-cpu", "x64"], arm.0, arm.1).as_deref(),
            Some("x86_64-pc-windows-msvc")
        );
        let x64 = (TargetOs::Windows, TargetCpu::X64);

        assert_eq!(
            triple(&["-cpu", "arm64"], x64.0, x64.1).as_deref(),
            Some("aarch64-pc-windows-msvc")
        );
        assert_eq!(
            triple(&["-target", "aarch64-w64-mingw32"], x64.0, x64.1).as_deref(),
            Some("aarch64-pc-windows-gnu")
        );
    }
}
