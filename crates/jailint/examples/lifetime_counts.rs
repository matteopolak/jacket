//! Findings and allocation counts of the lifetime rules over some roots.
//!
//! `cargo run --release -p jailint --example lifetime_counts -- [--strict] ROOT...` prints the
//! findings of the rules that read lifetime CFGs, one sorted line each, on stdout, and the
//! allocations the lifetime rules requested on stderr (and those of the whole run, which is
//! mostly compiling). `--jobs=N` lints on N threads (allocation counts are exact only with one). `--off` runs with those rules off: the instructions of a run (`time -l`
//! on macOS, `perf stat` on Linux) minus those of the same run with `--off` are the rules' cost.
//! Diff the stdout of two builds to show that a change leaves the findings alone.
#![forbid(unsafe_code)]
use std::path::PathBuf;

use jailint::config::{Config, Level};
use jailint::driver::{Options, run};

#[global_allocator]
static ALLOCATOR: jaic::memory_limit::CountingAllocator<mimalloc::MiMalloc> =
    jaic::memory_limit::CountingAllocator(mimalloc::MiMalloc);

/// The rules that read lifetime CFGs.
const LIFETIME_RULES: &[&str] = &[
    "use_after_free",
    "double_free",
    "returned_local_address",
    "temp_storage_escape",
    "pointer_lifetime",
    "pointer_into_resizable",
    "remove_in_for",
];

fn main() {
    let mut strict = false;
    let mut off = false;
    let mut workers = 1;
    let paths: Vec<PathBuf> = std::env::args_os()
        .skip(1)
        .filter_map(|arg| match arg.to_str() {
            Some("--strict") => {
                strict = true;
                None
            }
            Some(jobs) if jobs.starts_with("--jobs=") => {
                workers = jobs["--jobs=".len()..].parse().expect("--jobs=N");
                None
            }
            Some("--off") => {
                off = true;
                None
            }
            _ => Some(PathBuf::from(arg)),
        })
        .collect();

    assert!(!paths.is_empty(), "supply lint roots, e.g. stdlib");
    let mut config = Config::default();

    if strict {
        config.lifetime_mode = Some(jacket_config::LifetimeMode::Strict);
        config.flag_lifetime_mode = config.lifetime_mode;
    }

    for rule in jailint::RULES {
        let on = LIFETIME_RULES.contains(&rule.name) && !off;

        config.levels.flags.insert(
            rule.name.into(),
            if on {
                Level::Warn
            } else {
                Level::Allow
            },
        );
    }

    for rule in jaic::meaning::rules::RULES {
        config.levels.flags.insert(rule.name.into(), Level::Allow);
    }

    let mut compiler_options = jaic::sema::Options::host();

    jaic::target::select_os_cpu(&mut compiler_options, None, None);
    jaic::memory_limit::arm(isize::MAX.unsigned_abs());
    jaic::memory_limit::count_allocations(true);

    let before = jaic::memory_limit::tally();
    let result = run(&Options {
        compiler_options,
        source: None,
        paths,
        import_dirs: Vec::new(),
        stdlib: jaic::default_stdlib_dir(),
        config,
        jobs: workers,
        verbose: false,
        add_sources: Vec::new(),
        library: false,
        limits: jaic::ide::lint_compile::CheckLimits::new(0, 0.0),
        overlay: std::collections::BTreeMap::new(),
    });
    let spent = jaic::memory_limit::tally().since(before);

    jaic::memory_limit::count_allocations(false);

    let mut lines: Vec<String> = result
        .lints
        .iter()
        .filter(|f| LIFETIME_RULES.contains(&f.rule))
        .map(|f| {
            let labels: Vec<_> = f
                .secondary
                .iter()
                .map(|l| format!("{}:{}-{} {}", l.path, l.start, l.end, l.message))
                .collect();

            format!(
                "{} {} {}:{}-{} {} {:?}",
                f.rule,
                f.level.as_str(),
                f.path,
                f.start,
                f.end,
                f.message,
                labels
            )
        })
        .collect();

    lines.sort();

    for line in &lines {
        println!("{line}");
    }

    eprintln!(
        "lifetime-counts findings={} lifetime_allocations={} all_allocations={}",
        lines.len(),
        jailint::lifetime_allocations(),
        spent.allocations
    );
}
