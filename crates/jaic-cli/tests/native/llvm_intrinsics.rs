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

    let dir = TempDir::new("native-llvm-bit-intrinsics");
    let source = repo_root().join("tests/compiler/semantics/llvm-bit-intrinsics.jai");
    let text = std::fs::read_to_string(&source).unwrap();
    let expected = jaic::test_expectations::Expectations::parse(&text)
        .unwrap()
        .outputs(jaic::test_expectations::Stream::Stdout)
        .first()
        .expect("the program ends with its expected output")
        .replace('\r', "");

    for backend in ["cranelift", "llvm"] {
        let exe = exe_path(&dir, backend);
        let build = jaic()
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
            line.starts_with(&format!("{backend} ")) && !line.contains("fallback"),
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

/// The `#asm` string compares are LLVM's: the fallback names them, as `Capabilities` does.
#[test]
fn the_asm_string_compares_are_named_as_llvms() {
    if !cfg!(target_arch = "x86_64") {
        return;
    }

    let dir = TempDir::new("native-asm-string-compare-gap");
    let source = repo_root().join("tests/compiler/regressions/asm-string-compare.jai");
    let exe = exe_path(&dir, "compare");
    let build = jaic()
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
            && line
                .contains("fallback: Cranelift does not support the `#asm` SSE4.2 string compares"),
        "{line}"
    );
}
