//! What Cranelift lowers itself and what it names as LLVM's. `#intrinsic "llvm.*"` procedures: Cranelift lowers the bit operations itself, so a program
//! that calls them stays in Cranelift and prints what LLVM's build prints.
use std::process::Command;

use test_support::TempDir;

use super::{exe_path, jaic, repo_root};

#[test]
fn bit_intrinsics_build_in_cranelift_and_agree_with_llvm() {
    if cfg!(all(windows, not(target_arch = "x86_64"))) {
        return;
    }

    bit_intrinsics_agree(&["cranelift", "llvm"]);
}

/// The same with our own code generator (`crates/jaic-direct/src/lib.rs`).
#[test]
fn bit_intrinsics_agree_with_direct() {
    bit_intrinsics_agree(&["direct"]);
}

/// Each of `backends` builds the program itself (no fallback) and prints the expected output.
fn bit_intrinsics_agree(backends: &[&str]) {
    let dir = TempDir::new(&format!(
        "native-llvm-bit-intrinsics-{}",
        backends.join("-")
    ));
    let source = repo_root().join("tests/compiler/semantics/llvm-bit-intrinsics.jai");
    let text = std::fs::read_to_string(&source).unwrap();
    let expected = jaic::test_expectations::Expectations::parse(&text)
        .unwrap()
        .outputs(jaic::test_expectations::Stream::Stdout)
        .first()
        .expect("the program ends with its expected output")
        .replace('\r', "");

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
        let line = test_support::status::backend(&stderr).unwrap();

        assert!(
            (line == backend || line.starts_with(&format!("{backend} ")))
                && !line.contains("fallback"),
            "{line}"
        );
        let run = Command::new(&exe).output().unwrap();

        assert_eq!(
            String::from_utf8_lossy(&run.stdout).replace('\r', ""),
            expected,
            "{backend}"
        );
    }
}

/// `#asm` blocks are left to LLVM, and the fallback says so.
#[test]
fn a_cranelift_build_with_asm_falls_back_to_llvm() {
    if !cfg!(target_arch = "x86_64") {
        return;
    }

    let dir = TempDir::new("native-asm-string-compare-gap");
    let source = repo_root().join("tests/compiler/regressions/asm-string-compare.jai");
    let exe = exe_path(&dir, "compare");
    let build = jaic!()
        .env("JAIC_PROGRESS", "plain")
        .args(["-backend", "cranelift"])
        .arg(&source)
        .arg("-exe")
        .arg(&exe)
        .current_dir(&dir)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&build.stderr);

    assert!(build.status.success(), "{stderr}");
    let line = test_support::status::backend(&stderr).unwrap();

    assert!(
        line.starts_with("llvm ")
            && line.contains("fallback: Cranelift does not support an `#asm` block"),
        "{line}"
    );
}

/// A block of only the processor queries stays on Cranelift, with the answers LLVM gives.
#[test]
fn a_cranelift_build_takes_the_processor_query_blocks() {
    if !cfg!(target_arch = "x86_64") {
        return;
    }

    let dir = TempDir::new("native-asm-processor-queries");
    let source = repo_root().join("tests/compiler/regressions/asm-processor-queries.jai");

    for backend in ["cranelift", "llvm"] {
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

        assert!(build.status.success(), "{stderr}");
        let line = test_support::status::backend(&stderr).unwrap();

        assert!(
            line.starts_with(backend) && !line.contains("fallback"),
            "{line}"
        );
        let run = Command::new(&exe).output().unwrap();

        assert_eq!(
            String::from_utf8_lossy(&run.stdout).replace('\r', ""),
            "ok\n",
            "{backend}"
        );
    }
}

/// Our own code generator writes the blocks itself, and the program's hashes of the
/// hardware's answers match.
#[test]
// arm64 has no lowering for them: LLVM builds these there.
#[cfg(target_arch = "x86_64")]
fn the_asm_string_compares_build_with_direct() {
    let dir = TempDir::new("native-asm-string-compare-direct");

    for name in ["asm-string-compare", "asm-string-compare-operands"] {
        let source = repo_root().join(format!("tests/compiler/regressions/{name}.jai"));
        let exe = exe_path(&dir, name);
        let build = jaic!()
            .env("JAIC_PROGRESS", "plain")
            .args(["-backend", "direct"])
            .arg(&source)
            .arg("-exe")
            .arg(&exe)
            .current_dir(&dir)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&build.stderr);

        assert!(build.status.success(), "{name}: {stderr}");
        assert_eq!(
            test_support::status::backend(&stderr).as_deref(),
            Some("direct"),
            "{name}"
        );

        let run = Command::new(&exe).output().unwrap();

        assert!(
            run.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&run.stderr)
        );
    }
}
