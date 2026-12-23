//! Ours: every access `-backend direct` leaves without a null check, in code the entry reaches,
//! is one `jaic::ir::NullChecks` (what the other native backends use) proves safe, on x86-64 and
//! on arm64.
//!
//! The direct backend checks every access through an address that is not real by construction (a
//! slot, global, function or foreign address, a value the frontend vouches for, or an offset from
//! one) and leaves the search for redundant checks to the other backends. In a debug build, which
//! this test is, it also runs `NullChecks` beside its own decision and asserts at every access that
//! an access it leaves unchecked is one `NullChecks` proves safe. This test lowers whole programs
//! through it, each in a process of its own (a program's compile-time code may end its process):
//! the repository's examples, the compiler regression and semantics programs, and programs from
//! `tools/differential/jaigen.py`. It prints how many more accesses direct checks than
//! `NullChecks` would.
//!
//! `a_sample_of_programs` lowers the examples, every fourth corpus program and a few generated
//! ones; `every_program` (ignored: about 1,200 compiles) lowers all of them.
#![cfg(debug_assertions)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use jaic::sema::{Compiler, NativeFs, Options};
use jaic::target::{Target, TargetCpu, TargetOs};
use jaic_direct::func::nulls::counts;

/// The argument that makes a run of this test a child, followed by its target and program:
/// `<x64|arm64>|<path>`. The harness takes it as a second name filter, which the test passes.
const ONE: &str = "direct-null-subset-one=";

/// The line a child reports on.
const REPORT: &str = "direct-null-subset:";

/// The line a child reports a program it did not lower on: `refused <why>` or `compile <why>`.
const SKIPPED: &str = "direct-null-subset-skipped:";

/// What the backend says when the assertion fails.
const VIOLATION: &str = "which NullChecks does not prove safe";

/// Blocks a `#run` may execute.
const RUN_BUDGET: u64 = 200_000_000;

/// The programs: the examples with a `main.jai`, every `step`th regression and semantics
/// program, and `generated` programs from `jaigen.py` written into `scratch`.
fn programs(scratch: &Path, step: usize, generated: u64) -> Vec<PathBuf> {
    let root = test_support::repo::root();
    let mut found = Vec::new();

    for entry in std::fs::read_dir(root.join("examples")).unwrap() {
        let main = entry.unwrap().path().join("main.jai");

        if main.is_file() {
            found.push(main);
        }
    }

    let mut corpus = Vec::new();

    for dir in ["tests/compiler/regressions", "tests/compiler/semantics"] {
        for entry in std::fs::read_dir(root.join(dir)).unwrap() {
            let path = entry.unwrap().path();

            if path.extension().is_some_and(|e| e == "jai") {
                corpus.push(path);
            }
        }
    }

    corpus.sort();
    found.extend(corpus.into_iter().step_by(step));

    for seed in 1..=generated {
        let out = scratch.join(format!("gen{seed}.jai"));
        let made = Command::new("python3")
            .arg(root.join("tools/differential/jaigen.py"))
            .arg(seed.to_string())
            .arg("--out")
            .arg(&out)
            .status()
            .expect("python3 runs tools/differential/jaigen.py");

        assert!(made.success(), "jaigen.py {seed} failed");
        found.push(out);
    }

    found
}

/// In the child: compiles `path` for `cpu` on Linux, as `jaic` sets a program up, lowers it
/// through the direct backend and reports the counts. A program that does not compile for the
/// target, or that the backend refuses, reports nothing; any other failure of the backend panics.
fn lower_one(path: &Path, cpu: TargetCpu) {
    let stdlib = test_support::repo::stdlib();
    let inputs = jaic::project::ProgramInputs::for_file(&NativeFs, path, &stdlib);
    let mut options = Options::for_program(&NativeFs, path, &inputs);

    jaic::target::select_os_cpu(&mut options, Some(TargetOs::Linux), Some(cpu));
    options.debug_info = true;
    // A `#run` that does not end must not hang the test.
    options.eval_step_limit = Some(RUN_BUDGET);

    let mut compiler = Compiler::new(options, Arc::new(NativeFs));

    // What `jaic` does before a backend writes the program.
    let compiled = compiler
        .compile_program(path)
        .and_then(|()| compiler.prepare_compiled_output_for(&jaic_direct::CAPABILITIES));

    if let Err(e) = compiled {
        let text = e.render(&compiler.src.sources);
        let first = text.lines().next().unwrap_or("");
        // The message without the file and position before it.
        let why = first.split_once("error").map_or(first, |(_, rest)| rest);

        println!("{SKIPPED} compile error{why}");

        return;
    }

    let dir = test_support::TempDir::new("direct-null-subset-one");
    let native = jaic_native::Options {
        target: Some(Target::new(TargetOs::Linux, cpu)),
        ..jaic_native::Options::default()
    };
    let before = counts::get();

    match jaic_direct::emit_objects(&mut compiler.out.program, &native, &dir.path().join("p.o")) {
        Ok(_) => {}
        Err(jaic_direct::Error::Unsupported {
            what, ..
        }) => {
            println!("{SKIPPED} refused {what}");
            return;
        }
        Err(e) => panic!("{} ({cpu:?}): {e}", path.display()),
    }

    let after = counts::get();
    let mut out = std::io::stdout().lock();

    writeln!(
        out,
        "{REPORT} {} {} {} {}",
        after.accesses - before.accesses,
        after.direct - before.direct,
        after.reference - before.reference,
        after.extra - before.extra
    )
    .unwrap();
}

/// The sums over the programs lowered, per target: (programs, accesses, direct, reference, extra).
type Sums = [[u64; 5]; 2];

/// Per target, why programs were not lowered: the reason and the programs.
type Skips = [std::collections::BTreeMap<String, Vec<String>>; 2];

/// Lowers each of `programs` on both targets in a child process each, and sums what they report.
/// Panics naming every program whose lowering broke the rule or failed.
fn lower_all(test: &str, programs: &[PathBuf]) -> (Sums, Skips) {
    let jobs: Vec<(usize, &PathBuf)> = (0..2)
        .flat_map(|k| programs.iter().map(move |p| (k, p)))
        .collect();
    let next = AtomicUsize::new(0);
    let sums = std::sync::Mutex::new([[0u64; 5]; 2]);
    let failures = std::sync::Mutex::new(Vec::new());
    let skips = std::sync::Mutex::new(Skips::default());
    let exe = std::env::current_exe().unwrap();
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));

    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&(k, path)) = jobs.get(i) else {
                        break;
                    };
                    let cpu = ["x64", "arm64"][k];
                    let ran = Command::new(&exe)
                        .args([test, "--exact", "--include-ignored", "--nocapture"])
                        .arg("--test-threads=1")
                        .arg(format!("{ONE}{cpu}|{}", path.display()))
                        .output()
                        .unwrap();
                    let (stdout, stderr) = (
                        String::from_utf8_lossy(&ran.stdout),
                        String::from_utf8_lossy(&ran.stderr),
                    );

                    // The assertion, or a failure the backend reported (`lower_one` panics).
                    if stderr.contains(VIOLATION) || stderr.contains("null_check_subset.rs") {
                        failures
                            .lock()
                            .unwrap()
                            .push(format!("{} ({cpu}): {stderr}", path.display()));
                        continue;
                    }

                    // A crash, or a panic elsewhere in the compiler, is not a program that was skipped.
                    if ran.status.code().is_none() || stderr.contains("panicked at") {
                        failures.lock().unwrap().push(format!(
                            "{} ({cpu}): {}\n{stderr}",
                            path.display(),
                            ran.status
                        ));
                        continue;
                    }

                    // The harness writes `test <name> ... ` before it on the same line.
                    let Some(line) = stdout
                        .lines()
                        .find_map(|l| l.split_once(REPORT).map(|p| p.1))
                    else {
                        let why = stdout
                            .lines()
                            .find_map(|l| l.split_once(SKIPPED).map(|p| p.1.trim().to_string()))
                            .unwrap_or_else(|| "the process ended in compile-time code".into());

                        skips.lock().unwrap()[k]
                            .entry(why)
                            .or_default()
                            .push(path.display().to_string());

                        continue;
                    };
                    let n: Vec<u64> = line
                        .split_whitespace()
                        .map(|w| w.parse().unwrap())
                        .collect();
                    let mut sums = sums.lock().unwrap();

                    sums[k][0] += 1;

                    for (s, v) in sums[k][1..].iter_mut().zip(n) {
                        *s += v;
                    }
                }
            });
        }
    });

    let failures = failures.into_inner().unwrap();

    assert!(failures.is_empty(), "{}", failures.join("\n"));
    (sums.into_inner().unwrap(), skips.into_inner().unwrap())
}

/// Runs the child's lowering when this process is a child; `true` then.
fn child() -> bool {
    let Some(one) = std::env::args().find_map(|a| a.strip_prefix(ONE).map(str::to_string)) else {
        return false;
    };
    let (cpu, path) = one.split_once('|').unwrap();
    let cpu = if cpu == "arm64" {
        TargetCpu::Arm64
    } else {
        TargetCpu::X64
    };

    lower_one(Path::new(path), cpu);
    true
}

/// Lowers `programs`, checks enough of them lowered on each target, and prints the counts.
fn check(test: &str, programs: &[PathBuf]) {
    let (sums, skips) = lower_all(test, programs);

    for (k, name) in ["x86-64", "arm64"].iter().enumerate() {
        let [lowered, accesses, direct, reference, extra] = sums[k];

        eprintln!(
            "{name}: {lowered} of {} programs lowered; accesses in reachable code of checked \
             functions: {accesses}; checked by direct: {direct}, by NullChecks: {reference}; \
             extra: {extra} ({:.1}% more checks than NullChecks).",
            programs.len(),
            100.0 * extra as f64 / reference.max(1) as f64
        );

        for (why, paths) in &skips[k] {
            let root = test_support::repo::root().display().to_string();
            let names: Vec<_> = paths.iter().map(|p| p.replace(&root, "")).collect();

            eprintln!(
                "  {name} not lowered, {} ({}): {}",
                paths.len(),
                why,
                names.join(" ")
            );
        }

        // Far fewer means the comparison did not run.
        assert!(
            lowered as usize * 2 > programs.len(),
            "only {lowered} of {} programs lowered for {name}",
            programs.len()
        );
        // An access NullChecks checks is one direct checks (the backend asserts it), so direct's
        // checks are NullChecks's and the extra ones.
        assert_eq!(direct, reference + extra, "{name}");
    }
}

#[test]
fn a_sample_of_programs() {
    if child() {
        return;
    }

    let dir = test_support::TempDir::new("direct-null-subset");

    check("a_sample_of_programs", &programs(dir.path(), 4, 5));
}

#[test]
#[ignore = "lowers about 600 programs on two targets; run with `--ignored`"]
fn every_program() {
    if child() {
        return;
    }

    let dir = test_support::TempDir::new("direct-null-subset");

    check("every_program", &programs(dir.path(), 1, 20));
}
