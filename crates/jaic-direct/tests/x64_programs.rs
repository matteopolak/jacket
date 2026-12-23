//! Ours: whole Jai programs through `-backend direct` on x86-64 Linux, through the binary
//! encoders and the ELF writer, compared with the same program
//! built by LLVM unoptimized (and by Cranelift where it builds it): exit status and standard output.
//! A program LLVM cannot build, or that makes no executable, is not one of the cases.
//!
//! `a_sample_of_programs_matches` runs a few; `every_program_matches` (ignored: it builds about
//! 600 programs three times) runs `tests/compiler/regressions`, `tests/compiler/semantics` and the
//! runtime cases of `tests/corpus`; none is refused.
use std::path::{Path, PathBuf};
use std::process::Command;

use test_support::TempDir;

/// What a build and run gave: exit status and standard output, or why it did not run.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Ran(Option<i32>, String),
    NotBuilt(String),
}

fn jaic() -> PathBuf {
    test_support::toolchain::built_jaic()
}

fn build_and_run(source: &Path, exe: &Path, backend: &str) -> Outcome {
    let mut build = Command::new(jaic());

    build
        .args(["-backend", backend, "-quiet"])
        .arg(source)
        .arg("-exe")
        .arg(exe)
        .current_dir(source.parent().unwrap())
        .env("JAIC_STDLIB", test_support::repo::stdlib());

    let built = build.output().expect("jaic runs");

    if !built.status.success() {
        return Outcome::NotBuilt(String::from_utf8_lossy(&built.stderr).into_owned());
    }

    match Command::new(exe)
        .current_dir(source.parent().unwrap())
        .output()
    {
        Ok(out) => Outcome::Ran(
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
        ),
        Err(e) => Outcome::NotBuilt(e.to_string()),
    }
}

/// `Ok(true)` when the program matches, `Ok(false)` when it is not a case; else what differs. The
/// reference is LLVM's unoptimized build; Cranelift's must agree too where it builds the program.
fn compare(source: &Path, dir: &Path, n: usize) -> Result<bool, String> {
    let reference = build_and_run(source, &dir.join(format!("ref{n}")), "llvm");

    if matches!(reference, Outcome::NotBuilt(_)) {
        return Ok(false);
    }

    let direct = build_and_run(source, &dir.join(format!("direct{n}")), "direct");

    if direct != reference {
        return Err(format!(
            "{}: llvm {reference:?}, direct {direct:?}",
            source.display()
        ));
    }

    let cranelift = build_and_run(source, &dir.join(format!("cranelift{n}")), "cranelift");

    if !matches!(cranelift, Outcome::NotBuilt(_)) && cranelift != direct {
        return Err(format!(
            "{}: cranelift {cranelift:?}, direct {direct:?}",
            source.display()
        ));
    }

    Ok(true)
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

    out
}

/// Compares every program of `sources` and returns how many were cases.
fn check_all(sources: &[PathBuf]) -> usize {
    let dir = TempDir::new("direct-x64-programs");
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
        "tests/compiler/native/fibers/switch.jai",
    ]
    .iter()
    .map(|p| root.join(p))
    .collect();

    assert_eq!(check_all(&sample), sample.len());
}

#[test]
#[ignore = "builds about 600 programs three times; run with `--ignored`"]
fn every_program_matches() {
    let cases = check_all(&sources());

    // LLVM builds nearly all of them; far fewer means the comparison did not run.
    assert!(cases > 500, "only {cases} programs were compared");
}

/// `tests/compiler/native/c-long-double` copied to `dir`, with its C library built.
fn long_double_fixture(dir: &Path) -> PathBuf {
    let from = test_support::repo::root().join("tests/compiler/native/c-long-double");

    for entry in std::fs::read_dir(&from).unwrap() {
        let path = entry.unwrap().path();

        std::fs::copy(&path, dir.join(path.file_name().unwrap())).unwrap();
    }

    let out = Command::new("cc")
        .args(["-shared", "-fPIC", "-o", "liblongdouble.so", "longdouble.c"])
        .current_dir(dir)
        .output()
        .expect("`cc` is needed (`apt-get install gcc`)");

    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    dir.to_path_buf()
}

/// x87 `long double`: results in `st(0)`, by-value arguments, callbacks, and the soft-numbers
/// routines, against LLVM, which computes on the x87 unit itself.
#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn long_double_programs_match_llvm() {
    let tmp = TempDir::new("direct-x64-long-double");
    let dir = long_double_fixture(tmp.path());

    for name in ["callbacks", "foreign_calls", "libm-foreign", "soft-x87"] {
        let source = dir.join(format!("{name}.jai"));
        let llvm = build_and_run(&source, &dir.join(format!("{name}-llvm")), "llvm");
        let direct = build_and_run(&source, &dir.join(format!("{name}-direct")), "direct");

        assert!(
            matches!(llvm, Outcome::Ran(Some(0), _)),
            "{name}: llvm {llvm:?}"
        );
        assert_eq!(direct, llvm, "{name}");
    }
}

/// What the interpreter prints for `source`, with its exit status.
fn interpret(source: &Path) -> Outcome {
    let out = Command::new(jaic())
        .args(["-interp", "-quiet"])
        .arg(source)
        .current_dir(source.parent().unwrap())
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .output()
        .expect("jaic runs");

    Outcome::Ran(
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

/// A `long double` converted to an integer saturates past the integer's range and gives 0 for NaN
/// (the programs' own comments say so, and the interpreter does it). The LLVM backend used a plain
/// `fptosi`, which is poison out of range and gave the x87 "integer indefinite"
/// `-9223372036854775808`; it now uses `llvm.fptosi.sat`, so all three agree. Before the fix the
/// last line of `precision.jai` read `-9223372036854775808 -9223372036854775808
/// -9223372036854775808 0 12345` under LLVM and `9223372036854775807 -9223372036854775808 0
/// 18446744073709551615 12345` under the interpreter and `direct`, and `libm-calls.jai` stopped at
/// its assertion on line 102.
#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn long_double_to_integer_saturates_on_every_backend() {
    let tmp = TempDir::new("direct-x64-long-double-saturate");
    let dir = long_double_fixture(tmp.path());

    for name in ["precision", "libm-calls"] {
        let source = dir.join(format!("{name}.jai"));
        let direct = build_and_run(&source, &dir.join(format!("{name}-direct")), "direct");
        let llvm = build_and_run(&source, &dir.join(format!("{name}-llvm")), "llvm");

        assert_eq!(direct, interpret(&source), "{name}");
        assert_eq!(llvm, direct, "{name}");
    }
}

/// The interpreter's software x87 arithmetic matches the x87 unit on edge encodings
/// (multiplication and division of the `edge` values of `soft-x87.jai`): the default NaN is the
/// negative "real indefinite", and of two NaN operands the larger significand wins. The direct
/// backend's soft-numbers routines agree with the unit too (`long_double_programs_match_llvm`).
#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn interpreter_x87_edge_arithmetic_matches_the_x87_unit() {
    let tmp = TempDir::new("direct-x64-soft-x87");
    let dir = long_double_fixture(tmp.path());
    let source = dir.join("soft-x87.jai");
    let direct = build_and_run(&source, &dir.join("soft-x87-direct"), "direct");

    assert_eq!(interpret(&source), direct);
}
