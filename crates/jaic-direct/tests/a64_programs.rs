//! Ours: whole Jai programs through `-backend direct` for arm64 Linux (`-target
//! aarch64-linux-gnu`), through the binary encoder and the ELF writer, linked by jaic's cross link
//! (`aarch64-linux-gnu-gcc`) and run natively on an arm64 host and otherwise under `qemu-aarch64 -L /usr/aarch64-linux-gnu`, compared
//! with the same program built by LLVM unoptimized for arm64 (and by Cranelift where it builds it):
//! exit status and standard output. A program LLVM cannot build, or that makes no executable, is not
//! one of the cases.
//!
//! `a_sample_of_programs_matches` runs a few; `every_program_matches` (ignored: it builds about
//! 600 programs three times) runs `tests/compiler/regressions`, `tests/compiler/semantics` and the
//! runtime cases of `tests/corpus`. A missing runner or cross linker fails with the install
//! command.
use std::path::{Path, PathBuf};
use std::process::Command;

use test_support::TempDir;

const TARGET: &str = "aarch64-linux-gnu";
const SYSROOT: &str = "/usr/aarch64-linux-gnu";
const HINT: &str = "install the arm64 runner with `apt-get install qemu-user gcc-aarch64-linux-gnu libc6-dev-arm64-cross`";

/// What a build and run gave: exit status and standard output, or why it did not run.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Ran(Option<i32>, String),
    NotBuilt(String),
}

fn jaic() -> PathBuf {
    test_support::toolchain::built_jaic()
}

/// Whether the host runs arm64 Linux programs itself, so no emulator is needed.
const NATIVE: bool = cfg!(target_arch = "aarch64");

/// What runs `exe`: itself on an arm64 host, else `qemu-aarch64` over the cross C library. A
/// missing runner or cross linker fails with the install command.
fn runner(exe: &Path) -> Command {
    check_tools();

    if NATIVE {
        return Command::new(exe);
    }

    let mut command = Command::new(test_support::toolchain::find("qemu-aarch64").expect("checked"));

    command.arg("-L").arg(SYSROOT).arg(exe);
    command
}

/// Fails with the install command when the cross linker, or off arm64 the emulator and the C
/// library it needs, is missing.
fn check_tools() {
    assert!(
        test_support::toolchain::find("aarch64-linux-gnu-gcc").is_some(),
        "`aarch64-linux-gnu-gcc` is needed and not installed; {HINT}"
    );

    if NATIVE {
        return;
    }

    assert!(
        test_support::toolchain::find("qemu-aarch64").is_some(),
        "`qemu-aarch64` is needed and not installed; {HINT}"
    );
    assert!(Path::new(SYSROOT).is_dir(), "{SYSROOT} is missing; {HINT}");
}

fn build_and_run(source: &Path, exe: &Path, backend: &str) -> Outcome {
    let built = Command::new(jaic())
        .args(["-backend", backend, "-quiet", "-target", TARGET])
        .arg(source)
        .arg("-exe")
        .arg(exe)
        .current_dir(source.parent().unwrap())
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .output()
        .expect("jaic runs");

    if !built.status.success() {
        return Outcome::NotBuilt(String::from_utf8_lossy(&built.stderr).into_owned());
    }

    match runner(exe).current_dir(source.parent().unwrap()).output() {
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
    check_tools();
    let dir = TempDir::new("direct-a64-programs");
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
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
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
#[ignore = "builds about 600 programs three times under qemu; run with `--ignored`"]
fn every_program_matches() {
    let cases = check_all(&sources());

    // LLVM builds nearly all of them; far fewer means the comparison did not run.
    assert!(cases > 500, "only {cases} programs were compared");
}

/// `tests/compiler/native/<fixture>` copied to a scratch directory, with its C library built for
/// arm64 by the cross compiler as `lib<stem>.so` (found through the program's rpath).
fn cross_fixture(fixture: &str, stem: &str) -> TempDir {
    check_tools();
    let dir = TempDir::new(&format!("direct-a64-{fixture}"));
    let from = test_support::generated::native_fixture(fixture);
    let from = from.path();

    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();

        std::fs::copy(&path, dir.path().join(path.file_name().unwrap())).unwrap();
    }

    let out = Command::new("aarch64-linux-gnu-gcc")
        .args(["-shared", "-fPIC", "-o"])
        .arg(format!("lib{stem}.so"))
        .arg(format!("{stem}.c"))
        .current_dir(dir.path())
        .output()
        .unwrap_or_else(|e| panic!("aarch64-linux-gnu-gcc: {e}; {HINT}"));

    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    dir
}

/// Builds `program` of `dir` with `backend` and runs it.
fn run_in(dir: &Path, program: &str, backend: &str) -> Outcome {
    let name = program.trim_end_matches(".jai");

    build_and_run(
        &dir.join(program),
        &dir.join(format!("{name}-{backend}")),
        backend,
    )
}

/// C aggregates by value both ways and through Jai callbacks (`c-structs-by-value`), against the
/// fixture's known output.
#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn c_structs_by_value() {
    let dir = cross_fixture("c-structs-by-value", "structs");
    let calls = "{11, 22} {2, 4, 6} {5, 6, 7, 8} 10 {-7, 9} {99, 2.5} {11, 22, 33} {11, 22}\n832\n8940414\n";
    let callbacks = "{111, 47} {10, 20, 30, 40} {8, 4}\n832\n{12, 10.25} {7.5, 5.25}\n8940414\n";

    assert_eq!(
        run_in(dir.path(), "foreign_calls.jai", "direct"),
        Outcome::Ran(Some(0), calls.into())
    );
    assert_eq!(
        run_in(dir.path(), "callbacks.jai", "direct"),
        Outcome::Ran(Some(0), callbacks.into())
    );
}

/// The generated shape fixtures, which check themselves and print `ok`: aggregates of every
/// class (`c-aggregate-abi`), through `...` read by `va_arg` (`c-variadic-aggregates`), and
/// returned (`c-struct-returns`).
#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn c_aggregate_shapes() {
    for (fixture, stem) in [
        ("c-aggregate-abi", "shapes"),
        ("c-variadic-aggregates", "variadics"),
        ("c-struct-returns", "returns"),
    ] {
        let dir = cross_fixture(fixture, stem);
        let mut programs: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(stem) && n.ends_with(".jai"))
            .collect();

        programs.sort();
        assert!(!programs.is_empty(), "{fixture}");

        for program in &programs {
            assert_eq!(
                run_in(dir.path(), program, "direct"),
                Outcome::Ran(Some(0), "ok\n".into()),
                "{fixture}/{program}"
            );
        }
    }
}

/// Binary128 `long double` (arm64 Linux): arguments and results in q registers, struct members,
/// callbacks and the soft-numbers arithmetic, against LLVM, which passes them the same way.
#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn c_long_double_matches_llvm() {
    let dir = cross_fixture("c-long-double", "longdouble");

    for program in [
        "callbacks.jai",
        "foreign_calls.jai",
        "libm-foreign.jai",
        "libm-calls.jai",
        "precision.jai",
    ] {
        let llvm = run_in(dir.path(), program, "llvm");

        assert!(
            matches!(llvm, Outcome::Ran(Some(0), _)),
            "{program}: llvm {llvm:?}"
        );
        assert_eq!(run_in(dir.path(), program, "direct"), llvm, "{program}");
    }
}

/// A disagreement that is not ours: binary128 `0.0 / 0.0` gives the Arm default NaN
/// `0x7fff8000_0000...0` with `-backend direct` and `-backend cranelift`, which both call the
/// program's soft-numbers routines, and `0x7fff_ffff_..._ffff` with LLVM, which calls libgcc's
/// `__divtf3`: the aarch64 configuration of libgcc's soft-fp (`sfp-machine.h`, `_FP_NANFRAC_Q`)
/// makes a NaN with every payload bit set. arm64 has no binary128 unit, so neither is the
/// hardware's. `soft-x87.jai` differs from LLVM on its `divide` hashes for this reason only.
/// Repro: this test, `cargo test -p jaic-direct --test a64_programs quad_nan`.
#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn quad_nan_of_zero_by_zero_is_the_arm_default_nan() {
    let dir = TempDir::new("direct-a64-quad-nan");
    let source = dir.path().join("quad_nan.jai");

    std::fs::write(
        &source,
        "#import \"Basic\";\n\
         Long_Double :: #jaic_type long_double;\n\
         main :: () {\n\
             zero: Long_Double = 0;\n\
             q := zero / zero;\n\
             bits := cast(*[2] u64) *q;\n\
             print(\"% %\\n\", formatInt(bits.*[1], base=16), formatInt(bits.*[0], base=16));\n\
         }\n",
    )
    .unwrap();

    let direct = run_in(dir.path(), "quad_nan.jai", "direct");

    assert_eq!(direct, Outcome::Ran(Some(0), "7fff800000000000 0\n".into()));
    assert_eq!(run_in(dir.path(), "quad_nan.jai", "cranelift"), direct);
    assert_eq!(
        run_in(dir.path(), "quad_nan.jai", "llvm"),
        Outcome::Ran(Some(0), "7fffffffffffffff ffffffffffffffff\n".into())
    );
}
