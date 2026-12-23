//! Ours: whole Jai programs through `-backend direct` on wasm32 and wasm64 (the binary encoder
//! and the wasm object writer, linked by `wasm-ld`, run by node 24's WASI), compared with the same
//! program built by LLVM: exit status and standard output. A program LLVM cannot build for wasm
//! is not one of the cases.
//!
//! `a_sample_of_programs_matches` runs a few; `every_program_matches` (ignored: it builds about
//! 600 programs twice per width) runs `tests/compiler/regressions`, `tests/compiler/semantics`
//! and the runtime cases of `tests/corpus`. Programs the lowering refuses are listed in
//! [`REFUSED`] with the reason, and checked to be refused by name.
use std::path::{Path, PathBuf};
use std::process::Command;

use test_support::TempDir;

/// Programs `-backend direct` refuses on wasm, and the construct it names.
/// Every program LLVM builds for wasm is built here too, so the list is empty.
const REFUSED: &[(&str, &str)] = &[];

/// The two widths, as `jaic` flags.
const WIDTHS: [&[&str]; 2] = [&["-target", "wasm32-wasi"], &["-os", "wasm"]];

/// What a build and run gave: exit status and standard output, or why it did not run.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Ran(Option<i32>, String),
    NotBuilt(String),
}

fn build_and_run(source: &Path, module: &Path, backend: &str, width: &[&str]) -> Outcome {
    let built = Command::new(test_support::toolchain::built_jaic())
        .args(["-backend", backend, "-quiet"])
        .args(width)
        .arg(source)
        .arg("-exe")
        .arg(module)
        .current_dir(source.parent().unwrap())
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .output()
        .expect("jaic runs");

    if !built.status.success() {
        return Outcome::NotBuilt(String::from_utf8_lossy(&built.stderr).into_owned());
    }

    let mut run = test_support::direct::wasi_runner().unwrap_or_else(|e| panic!("{e}"));

    match run
        .arg(module)
        .current_dir(source.parent().unwrap())
        .stdin(std::process::Stdio::null())
        .output()
    {
        Ok(out) => Outcome::Ran(
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
        ),
        Err(e) => Outcome::NotBuilt(e.to_string()),
    }
}

/// `Ok(true)` when the program matches on both widths, `Ok(false)` when it is not a case; else
/// what differs.
fn compare(source: &Path, dir: &Path, n: usize) -> Result<bool, String> {
    let mut case = false;

    for (w, width) in WIDTHS.iter().enumerate() {
        let reference = build_and_run(source, &dir.join(format!("ref{n}-{w}.wasm")), "llvm", width);

        if matches!(reference, Outcome::NotBuilt(_)) {
            continue;
        }

        case = true;

        let direct = build_and_run(
            source,
            &dir.join(format!("direct{n}-{w}.wasm")),
            "direct",
            width,
        );

        if direct != reference {
            return Err(format!(
                "{} {width:?}: llvm {reference:?}, direct {direct:?}",
                source.display()
            ));
        }
    }

    Ok(case)
}

fn sources() -> Vec<PathBuf> {
    let root = test_support::repo::root();
    let mut out = Vec::new();

    for dir in ["tests/compiler/regressions", "tests/compiler/semantics"] {
        let mut files: Vec<_> = std::fs::read_dir(root.join(dir))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "jai"))
            .collect();

        files.sort();
        out.extend(files);
    }

    let manifest: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("tests/corpus/manifest.json")).unwrap(),
    )
    .unwrap();

    for case in manifest["cases"].as_array().unwrap() {
        if case["kind"] == "program" && !case["runtime"].is_null() {
            out.push(
                root.join("tests/corpus")
                    .join(case["source"].as_str().unwrap()),
            );
        }
    }

    out.retain(|p| !REFUSED.iter().any(|(r, _)| p.ends_with(r)));
    out
}

/// Compares every program of `sources` and returns how many were cases.
fn check_all(sources: &[PathBuf]) -> usize {
    let dir = TempDir::new("direct-wasm-programs");
    let next = std::sync::atomic::AtomicUsize::new(0);
    let cases = std::sync::atomic::AtomicUsize::new(0);
    let failures = std::sync::Mutex::new(Vec::new());

    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                loop {
                    let n = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(source) = sources.get(n) else {
                        break;
                    };

                    match compare(source, dir.path(), n) {
                        Ok(case) => {
                            cases
                                .fetch_add(usize::from(case), std::sync::atomic::Ordering::Relaxed);
                        }
                        Err(f) => failures.lock().unwrap().push(f),
                    }
                }
            });
        }
    });

    let failures = failures.into_inner().unwrap();

    assert!(failures.is_empty(), "{}", failures.join("\n"));
    cases.into_inner()
}

#[test]
fn a_sample_of_programs_matches() {
    let root = test_support::repo::root();
    let sample: Vec<_> = [
        "tests/compiler/regressions/loop-forms.jai",
        "tests/compiler/regressions/hash-table-operations.jai",
        "tests/compiler/regressions/string-and-array-forms.jai",
        "tests/compiler/regressions/many-results.jai",
        "tests/compiler/semantics/call-through-held-pointer.jai",
        "tests/compiler/semantics/wide-int-ops.jai",
        "tests/compiler/semantics/wide-int-overflow.jai",
        "tests/compiler/regressions/asm-simd-extended.jai",
        "tests/compiler/regressions/asm-string-compare.jai",
        // On wasm32 its `write` (an `s64` length) is not the runtime's (a 32-bit one): the call
        // traps, in LLVM's module (`wasm-ld`'s signature-mismatch stub) and in ours.
        "tests/compiler/regressions/wasm-c-numeric.jai",
    ]
    .iter()
    .map(|p| root.join(p))
    .collect();

    assert_eq!(check_all(&sample), sample.len());
}

#[test]
#[ignore = "builds about 600 programs twice per width; run with `--ignored`"]
fn every_program_matches() {
    let cases = check_all(&sources());

    // LLVM builds most of them for wasm; far fewer means the comparison did not run.
    assert!(cases > 500, "only {cases} programs were compared");
}

#[test]
fn listed_programs_are_refused_by_name() {
    let dir = TempDir::new("direct-wasm-refused");
    let root = test_support::repo::root();

    for (i, (path, what)) in REFUSED.iter().enumerate() {
        let out = build_and_run(
            &root.join(path),
            &dir.path().join(format!("p{i}.wasm")),
            "direct",
            WIDTHS[1],
        );
        let Outcome::NotBuilt(message) = out else {
            panic!("{path} was built: {out:?}");
        };

        assert!(
            message.contains("direct does not support") && message.contains(what),
            "{path}: {message}"
        );
    }
}
