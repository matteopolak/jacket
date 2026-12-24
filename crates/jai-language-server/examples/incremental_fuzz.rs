//! Incremental-equals-fresh sessions over source files; see `tools/lsp/compare.py`.
//!
//! ```text
//! cargo run --release -p jai-language-server --example incremental_fuzz -- \
//!     [--seeds A..B] [--minutes N] [--scenarios N] [--declarations] [--comments] [--stdlib DIR] [--list FILE] FILE...
//! ```
//!
//! Each file runs once per seed. With `--minutes` the seeds go on from `A` until the time is up
//! (the long mode of the nightly job). A failure prints the file, the seed, the first difference
//! from a fresh server and the shortest edit script as code, and the exit status is 1.
//! `--declarations` runs only the scenario that adds, removes and replaces top-level declarations,
//! `--comments` only the one that edits white space and comments.
#[path = "support/typing_files.rs"]
mod typing_files;
#[path = "support/typing_session.rs"]
#[allow(
    dead_code,
    unused_imports,
    reason = "the checker serves other includers too"
)]
mod typing_session;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use typing_session::{Config, Input, Seeded};

fn main() {
    // Match jailsp's compiler thread; the parser's depth budget needs a large stack.
    let code = std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(run)
        .expect("spawn")
        .join()
        .expect("incremental_fuzz panicked");

    std::process::exit(code);
}

fn run() -> i32 {
    // Each lexing made from an edit is compared with a lexing of the whole text.
    jai_language_server::verify_relexing(true);

    let mut seeds = 0..4u64;
    let mut minutes = None;
    let mut config = Config::default();
    let mut stdlib = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../stdlib");
    let mut files = Vec::new();
    let mut args = std::env::args().skip(1);

    while let Some(arg) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| panic!("{arg} needs a value"));

        match arg.as_str() {
            "--seeds" => {
                let range = value();
                let (a, b) = range.split_once("..").expect("--seeds A..B");

                seeds = a.parse().expect("seed")..b.parse().expect("seed");
            }
            "--minutes" => minutes = Some(value().parse::<u64>().expect("minutes")),
            "--scenarios" => config.scenarios = value().parse().expect("count"),
            "--declarations" => config.declarations_only = true,
            "--comments" => config.comments_only = true,
            "--probes" => config.full_probes = value().parse().expect("count"),
            "--stdlib" => stdlib = PathBuf::from(value()),
            "--list" => {
                let list = std::fs::read_to_string(value()).expect("--list FILE");

                files.extend(list.lines().filter(|l| !l.is_empty()).map(PathBuf::from));
            }
            _ => files.push(PathBuf::from(arg)),
        }
    }

    let stdlib = jaic::paths::canonicalize_or_absolute(&stdlib).expect("stdlib directory");
    let environment = || typing_files::native_environment(stdlib.clone());
    let started = Instant::now();
    let limit = minutes.map(|m| Duration::from_secs(m * 60));
    let mut failed = false;
    let mut seed = seeds.start;

    // Without `--minutes` the seeds are a range; with it they run until the time is up.
    'seeds: loop {
        if limit.is_none() && seed >= seeds.end {
            break;
        }

        for file in &files {
            if limit.is_some_and(|l| started.elapsed() >= l) {
                break 'seeds;
            }

            let Some(opened) = typing_files::read_file_input(file) else {
                eprintln!("skipped {} (unreadable)", file.display());
                continue;
            };
            let input = Input {
                setup: opened.setup,
                docs: opened.docs,
                environment: &environment,
            };
            let report = typing_session::run_incremental(&input, config.clone(), Seeded(seed));

            println!(
                "{} seed {seed}: {} edits, {} comparisons, {} declarations replaced, {} checked again ({}), {} failures",
                file.display(),
                report.edits,
                report.checks,
                report.declarations,
                report.fallbacks.total(),
                report
                    .fallbacks
                    .seen()
                    .map(|(reason, count)| format!("{} {count}", reason.name()))
                    .collect::<Vec<_>>()
                    .join(", "),
                report.failures.len()
            );

            for failure in &report.failures {
                failed = true;
                println!(
                    "FAIL {} seed {seed}: {}\nrun again: cargo run --release -p jai-language-server --example incremental_fuzz -- --seeds {seed}..{} --scenarios {}{} {}",
                    file.display(),
                    failure.describe(),
                    seed + 1,
                    config.scenarios,
                    if config.declarations_only {
                        " --declarations"
                    } else if config.comments_only {
                        " --comments"
                    } else {
                        ""
                    },
                    file.display()
                );
            }
        }

        seed += 1;

        if limit.is_none() && seed >= seeds.end {
            break;
        }
    }

    i32::from(failed)
}
