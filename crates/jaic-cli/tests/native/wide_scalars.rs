//! `s128`, `u128`, `float128` and `float16` in built programs (`tests/compiler/semantics/wide-scalars.jai`):
//! the host build runs and agrees with the folded constants, and a Windows cross build links,
//! as its toolchain has none of the 128-bit routines and `Runtime_Support`'s are used instead.
use std::path::{Path, PathBuf};
use std::process::Command;

use test_support::TempDir;

use super::{cranelift_builds_here, exe_path, jaic, repo_root};

/// A program that loads the fixture and exits with `check()`.
pub(super) fn wide_scalars_program(dir: &Path) -> std::path::PathBuf {
    let fixture = repo_root().join("tests/compiler/semantics/wide-scalars.jai");
    let program = dir.join("wide.jai");

    std::fs::write(
        &program,
        format!(
            "#load \"{}\";\n#import \"Basic\";\nmain :: () {{ exit(check()); }}\n",
            jacket_config::slashed(&fixture)
        ),
    )
    .unwrap();
    program
}

#[test]
fn wide_scalars_run_natively() {
    let dir = TempDir::new("native-wide-scalars");
    let program = wide_scalars_program(&dir);

    for flag in ["-O0", "-O2"] {
        let exe = dir.join(format!("wide{flag}"));
        let build = jaic!()
            .arg(&program)
            .arg(flag)
            .arg("-exe")
            .arg(&exe)
            .output()
            .unwrap();

        assert!(
            build.status.success(),
            "{flag}: {}",
            String::from_utf8_lossy(&build.stderr)
        );
        let run = Command::new(&exe).output().unwrap();

        assert_eq!(
            run.status.code(),
            Some(0),
            "{flag}: check() names the first mismatch"
        );
    }
}

#[test]
fn wide_scalars_link_for_windows() {
    let dir = TempDir::new("native-wide-scalars-windows");
    let program = wide_scalars_program(&dir);

    for (cpu, toolchain) in [
        ("x64", "x86_64-w64-mingw32-gcc"),
        ("arm64", "aarch64-w64-mingw32-clang"),
    ] {
        if cfg!(windows) || Command::new(toolchain).arg("--version").output().is_err() {
            continue;
        }

        let build = jaic!()
            .arg(&program)
            .args(["-os", "windows", "-cpu", cpu, "-exe"])
            .arg(dir.join(format!("wide-{cpu}")))
            .output()
            .unwrap();

        assert!(
            build.status.success(),
            "{cpu}: {}",
            String::from_utf8_lossy(&build.stderr)
        );
    }
}

/// Builds `source` with `backend` and returns the backend the `codegen` row names (which names the
/// code generator that wrote the program, with the reason when `-backend cranelift` was handed
/// to LLVM) and the executable.
fn build_with(dir: &Path, source: &Path, backend: &str, name: &str) -> (String, PathBuf) {
    let exe = exe_path(dir, name);
    let build = jaic!()
        .env("JAIC_PROGRESS", "plain")
        .args(["-backend", backend])
        .arg(source)
        .arg("-exe")
        .arg(&exe)
        .current_dir(dir)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&build.stderr);

    assert!(build.status.success(), "{backend}: {stderr}");
    let line = test_support::status::backend(&stderr)
        .unwrap_or_else(|| panic!("{backend}: no backend on the codegen row: {stderr}"));

    (line, exe)
}

/// The standard output the test program `source` ends with (`//= stdout`).
fn expected_stdout(source: &Path) -> String {
    let text = std::fs::read_to_string(source).unwrap();
    let found = jaic::test_expectations::Expectations::parse(&text).unwrap();

    found
        .outputs(jaic::test_expectations::Stream::Stdout)
        .first()
        .expect("the program ends with its expected output")
        .to_string()
}

/// Every `s128` and `u128` operation, on edge values, gives the results Python's integers give,
/// from Cranelift and from LLVM (`tests/compiler/semantics/wide-int-ops.jai`).
#[test]
fn wide_integer_operations_match_in_both_backends() {
    let dir = TempDir::new("native-wide-int-ops");
    let source = repo_root().join("tests/compiler/semantics/wide-int-ops.jai");
    let expected = expected_stdout(&source);

    for backend in ["cranelift", "llvm"] {
        let (line, exe) = build_with(&dir, &source, backend, &format!("ops-{backend}"));

        if cranelift_builds_here() || backend == "llvm" {
            assert!(
                line.starts_with(&format!("{backend} ")) && !line.contains("fallback"),
                "{line}"
            );
        }

        let run = Command::new(&exe).output().unwrap();

        assert_eq!(
            String::from_utf8_lossy(&run.stdout).replace('\r', ""),
            expected.replace('\r', ""),
            "{backend}"
        );
    }
}

/// The same operations from TPDE, which has no 128-bit instructions: `jaic::ir::legalize_func` writes
/// the operations 64-bit halves express and the C library's routines do the rest.
#[test]
#[cfg(all(feature = "tpde", target_os = "linux", target_arch = "x86_64"))]
fn wide_integer_operations_match_with_tpde() {
    let dir = TempDir::new("native-wide-int-ops-tpde");
    let source = repo_root().join("tests/compiler/semantics/wide-int-ops.jai");
    let (line, exe) = build_with(&dir, &source, "tpde", "ops-tpde");
    let run = Command::new(&exe).output().unwrap();

    assert_eq!(line, "tpde");
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        expected_stdout(&source)
    );
}

/// The same operations from our own code generator (docs/maintainers/native/direct-backend.md).
#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn wide_integer_operations_match_with_direct() {
    let dir = TempDir::new("native-wide-int-ops-direct");
    let source = repo_root().join("tests/compiler/semantics/wide-int-ops.jai");
    let (line, exe) = build_with(&dir, &source, "direct", "ops-direct");
    let run = Command::new(&exe).output().unwrap();

    assert_eq!(line, "direct");
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        expected_stdout(&source)
    );
}

/// `string_to_int` and printing of the 128-bit integers build with Cranelift: parsing the largest
/// `u128` and the smallest `s128`, and `stdlib/Basic/tests/wide-scalar-printing.jai`.
#[test]
fn wide_integer_text_builds_with_cranelift() {
    wide_text_builds_with("cranelift");
}

/// The same with our own code generator, which calls the soft-numbers procedures for the wide
/// floats and does the 128-bit integers itself.
#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn wide_scalar_text_builds_with_direct() {
    wide_text_builds_with("direct");
}

/// Parsing and printing the wide scalars with `backend`, which must not fall back.
fn wide_text_builds_with(backend: &str) {
    let dir = TempDir::new(&format!("native-wide-int-text-{backend}"));
    let parse = dir.join("parse.jai");

    std::fs::write(
        &parse,
        r#"#import "Basic";
main :: () {
    unsigned, fits := string_to_int("340282366920938463463374607431768211455", 10, u128);
    signed, ok := string_to_int("-170141183460469231731687303715884105728", 10, s128);
    over, over_fits := string_to_int("340282366920938463463374607431768211456", 10, u128);
    hex, hex_ok := string_to_int("ffffffffffffffffffffffffffffffff", 16, u128);

    print("% % % % % % %\n", unsigned, fits, signed, ok, over_fits, hex_ok, unsigned == hex);
    print("%\n", formatInt(unsigned, base = 16));
}
"#,
    )
    .unwrap();
    let (line, exe) = build_with(&dir, &parse, backend, "parse");

    if backend == "direct" {
        assert_eq!(line, "direct");
    } else if cranelift_builds_here() {
        assert!(
            line.starts_with("cranelift ") && !line.contains("fallback"),
            "{line}"
        );
    }

    let run = Command::new(&exe).output().unwrap();

    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "340282366920938463463374607431768211455 true -170141183460469231731687303715884105728 true false true true\nffffffffffffffffffffffffffffffff\n"
    );

    let printing = repo_root().join("stdlib/Basic/tests/wide-scalar-printing.jai");
    let (line, exe) = build_with(&dir, &printing, backend, "printing");

    // The 128-bit integers are not what Cranelift refuses there; `direct` never falls back.
    assert!(!line.contains("`s128`"), "{line}");

    if backend == "direct" {
        assert_eq!(line, "direct");
    }

    let run = Command::new(&exe).output().unwrap();
    let expected = expected_stdout(&printing);

    assert_eq!(
        String::from_utf8_lossy(&run.stdout).replace('\r', ""),
        expected.replace('\r', "")
    );
}

/// `float16` and `float128` arithmetic is not Cranelift's own: each operation becomes a call to a
/// soft-numbers procedure that is instantiated once the backend is known, so the build stays in
/// Cranelift with `-backend cranelift` and with no `-backend` at all.
#[test]
fn wide_float_text_builds_without_leaving_cranelift() {
    if !cranelift_builds_here() {
        return;
    }

    let dir = TempDir::new("native-wide-float-text");
    let source = repo_root().join("stdlib/Basic/tests/wide-scalar-printing.jai");
    let expected = expected_stdout(&source).replace('\r', "");
    let (line, exe) = build_with(&dir, &source, "cranelift", "explicit");

    assert!(
        line.starts_with("cranelift ") && !line.contains("fallback"),
        "{line}"
    );
    let run = Command::new(&exe).output().unwrap();

    assert_eq!(
        String::from_utf8_lossy(&run.stdout).replace('\r', ""),
        expected
    );

    let by_default = exe_path(&dir, "default");
    // Unflagged: a run with `JACKET_TEST_CODEGEN_UNITS` names LLVM there, and this build must name none.
    let build = test_support::command::jaic_unflagged(env!("CARGO_BIN_EXE_jaic"))
        .env("JAIC_PROGRESS", "plain")
        .arg(&source)
        .arg("-exe")
        .arg(&by_default)
        .current_dir(&dir)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&build.stderr);

    assert!(build.status.success(), "{stderr}");
    assert!(
        test_support::status::backend(&stderr)
            .is_some_and(|b| b.starts_with("cranelift ") && !b.contains("fallback")),
        "{stderr}"
    );
    let run = Command::new(&by_default).output().unwrap();

    assert_eq!(
        String::from_utf8_lossy(&run.stdout).replace('\r', ""),
        expected
    );
}

/// The overflow checks of `+`, `-` and `*` on `s128` and `u128` report exactly the operations
/// that overflow (`tests/compiler/semantics/wide-int-overflow.jai`): 66, 120 and 141 of the
/// 256 pairs of edge values for `u128`, 29, 28 and 104 for `s128`.
#[test]
fn wide_integer_overflow_checks_report_each_overflow() {
    overflow_checks_report_each_overflow("cranelift");
}

/// The same from TPDE, whose overflow checks of `+` and `-` are the halves `legalize` writes.
#[test]
#[cfg(all(feature = "tpde", target_os = "linux", target_arch = "x86_64"))]
fn wide_integer_overflow_checks_report_each_overflow_with_tpde() {
    overflow_checks_report_each_overflow("tpde");
}

/// The same from our own code generator (docs/maintainers/native/direct-backend.md).
#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn wide_integer_overflow_checks_report_each_overflow_with_direct() {
    overflow_checks_report_each_overflow("direct");
}

fn overflow_checks_report_each_overflow(backend: &str) {
    let dir = TempDir::new(&format!("native-wide-int-overflow-{backend}"));
    let fixture = repo_root().join("tests/compiler/semantics/wide-int-overflow.jai");
    let meta = dir.join("meta.jai");

    std::fs::write(
        &meta,
        format!(
            r##"#import "Basic";
#import "Compiler";

#run {{
    set_build_options_dc(.{{do_output = false}});
    w := compiler_create_workspace("prog");
    options := get_build_options(w);
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "overflow-prog";
    options.output_path = ".";
    options.arithmetic_overflow_check = .NONFATAL;
    set_build_options(options, w);
    add_build_string("#load \"{}\";", w);
}}
"##,
            jacket_config::slashed(&fixture)
        ),
    )
    .unwrap();
    let build = jaic!()
        .env("JAIC_PROGRESS", "plain")
        .args(["-backend", backend])
        .arg(&meta)
        .current_dir(&dir)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&build.stderr);

    assert!(build.status.success(), "{stderr}");

    if backend != "cranelift" || cranelift_builds_here() {
        assert!(
            test_support::status::backend(&stderr)
                .is_some_and(|b| b.starts_with(backend) && !b.contains("fallback")),
            "{stderr}"
        );
    }

    let run = Command::new(exe_path(&dir, "overflow-prog"))
        .output()
        .unwrap();
    let report = String::from_utf8_lossy(&run.stderr);
    let count = |op: &str, ty: &str| {
        report
            .lines()
            .filter(|l| {
                l.contains("arithmetic overflow")
                    && l.contains(&format!(" {op} "))
                    && l.ends_with(&format!("as {ty}"))
            })
            .count()
    };

    assert_eq!(
        [
            count("+", "u128"),
            count("-", "u128"),
            count("*", "u128"),
            count("+", "s128"),
            count("-", "s128"),
            count("*", "s128"),
        ],
        [66, 120, 141, 29, 28, 104],
        "{report}"
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "8216461478331189157\n"
    );
}
