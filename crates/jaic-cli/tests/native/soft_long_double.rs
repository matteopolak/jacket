//! The soft `long double` routines against the x87. LLVM computes the operations on the
//! processor, Cranelift calls the soft-numbers procedures: the program prints hashes of the
//! result bits (edge values, denormals, infinities, NaNs and ties among them), so the two builds
//! must print the same text. The x87 exists only on x86-64 outside Windows, so `native.rs` builds this file only
//! there.
use std::process::Command;

use test_support::TempDir;

use super::{exe_path, jaic, repo_root};

#[test]
fn soft_long_double_matches_the_x87() {
    soft_matches_the_x87("cranelift");
}

/// The same with our own code generator (docs/maintainers/native/direct-backend.md).
#[test]
#[cfg(target_os = "linux")]
fn soft_long_double_matches_the_x87_with_direct() {
    soft_matches_the_x87("direct");
}

/// LLVM's build (the x87) and `soft`'s (the routines) print the same rows.
fn soft_matches_the_x87(soft: &str) {
    let dir = TempDir::new(&format!("native-soft-x87-{soft}"));
    let source = repo_root().join("tests/compiler/native/c-long-double/soft-x87.jai");
    let mut outputs = Vec::new();

    for backend in ["llvm", soft] {
        let exe = exe_path(&dir, backend);
        let build = jaic!()
            .env("JAIC_PROGRESS", "plain")
            .args(["-backend", backend])
            .arg(&source)
            .arg("-exe")
            .arg(&exe)
            .current_dir(&dir)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&build.stderr);

        assert!(build.status.success(), "{backend}: {stderr}");
        let line = test_support::status::backend(&stderr).unwrap();

        assert!(
            (line == backend || line.starts_with(&format!("{backend} ")))
                && !line.contains("fallback"),
            "{line}"
        );
        let run = Command::new(&exe).output().unwrap();

        assert!(run.status.success(), "{backend} ran: {run:?}");
        outputs.push(String::from_utf8_lossy(&run.stdout).into_owned());
    }

    let (hardware, soft) = (&outputs[0], &outputs[1]);

    assert!(
        hardware.lines().count() > 200,
        "the program prints its rows"
    );

    for (row, (h, s)) in hardware.lines().zip(soft.lines()).enumerate() {
        assert_eq!(
            h, s,
            "row {row}: the x87 (first) and the routines (second) differ"
        );
    }

    assert_eq!(hardware.lines().count(), soft.lines().count());
}

/// The same two builds on the table of hardware results for edge encodings
/// (`crates/jaic/tests/fixtures/x87-edges.txt`): each must find no result that differs.
#[test]
fn soft_long_double_matches_the_x87_edge_table() {
    edge_table_with(&["llvm", "cranelift"]);
}

/// The same with our own code generator (docs/maintainers/native/direct-backend.md).
#[test]
#[cfg(target_os = "linux")]
fn soft_long_double_matches_the_x87_edge_table_with_direct() {
    edge_table_with(&["direct"]);
}

/// Each of `backends` finds no result of the table that differs.
fn edge_table_with(backends: &[&str]) {
    let dir = TempDir::new(&format!("native-soft-x87-table-{}", backends.join("-")));
    let source = repo_root().join("tests/compiler/native/c-long-double/soft-x87-table.jai");
    let table = repo_root().join("crates/jaic/tests/fixtures/x87-edges.txt");

    for &backend in backends {
        let exe = exe_path(&dir, backend);
        let build = jaic!()
            .env("JAIC_PROGRESS", "plain")
            .args(["-backend", backend])
            .arg(&source)
            .arg("-exe")
            .arg(&exe)
            .current_dir(&dir)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&build.stderr);

        assert!(build.status.success(), "{backend}: {stderr}");
        let run = Command::new(&exe).arg(&table).output().unwrap();
        let stdout = String::from_utf8_lossy(&run.stdout);

        assert!(
            run.status.success() && stdout.ends_with("differ 0\n"),
            "{backend}: {stdout}"
        );
    }
}

/// A `long double` converted to an integer saturates past the integer's range and gives 0 for NaN.
/// `precision.jai` and `libm-calls.jai` print and assert the saturated values, so LLVM, Cranelift
/// and TPDE (where this jaic has it) must print what the interpreter prints.
#[test]
fn long_double_to_integer_saturates_on_every_backend() {
    let mut backends = vec!["llvm", "cranelift"];

    if cfg!(all(feature = "tpde", target_os = "linux")) {
        backends.push("tpde");
    }

    saturates_with(&backends);
}

/// The same with our own code generator (docs/maintainers/native/direct-backend.md).
#[test]
#[cfg(target_os = "linux")]
fn long_double_to_integer_saturates_with_direct() {
    saturates_with(&["direct"]);
}

/// Each of `backends` prints what the interpreter prints.
fn saturates_with(backends: &[&str]) {
    let dir = TempDir::new(&format!(
        "native-long-double-saturate-{}",
        backends.join("-")
    ));

    for name in ["precision", "libm-calls"] {
        let source = repo_root().join(format!("tests/compiler/native/c-long-double/{name}.jai"));
        let interp = jaic!().arg("-interp").arg(&source).output().unwrap();

        assert!(interp.status.success(), "{name}: {interp:?}");
        let expected = String::from_utf8_lossy(&interp.stdout).into_owned();

        for backend in backends {
            let exe = exe_path(&dir, &format!("{name}-{backend}"));
            let build = jaic!()
                .args(["-backend", backend])
                .arg(&source)
                .arg("-exe")
                .arg(&exe)
                .current_dir(&dir)
                .output()
                .unwrap();

            assert!(
                build.status.success(),
                "{name} with {backend}: {}",
                String::from_utf8_lossy(&build.stderr)
            );
            let run = Command::new(&exe).output().unwrap();

            assert!(run.status.success(), "{name} with {backend}: {run:?}");
            assert_eq!(
                String::from_utf8_lossy(&run.stdout),
                expected,
                "{name} with {backend}"
            );
        }
    }
}
