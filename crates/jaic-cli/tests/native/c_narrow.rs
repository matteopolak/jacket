//! Integers narrower than a register, passed to C and back.
#![cfg(any(all(target_os = "linux", target_arch = "x86_64"), target_os = "macos"))]

use std::process::Command;

use test_support::{TempDir, toolchain};

use super::c_abi::{direct_runs, llvm_run};
use super::repo_root;

/// Narrow integers passed to C fill the bits it reads, and narrow results come back whole, on the System V x86-64
/// and Apple arm64 ABIs, with either backend.
#[test]
fn narrow_integers_reach_c_widened() {
    let fixture = repo_root().join("tests/compiler/native/c-narrow-arguments");
    let dir = TempDir::new("native-c-narrow-arguments");

    for name in ["narrow.c", "narrow.jai"] {
        std::fs::copy(fixture.join(name), dir.join(name)).unwrap();
    }

    let library = if cfg!(target_os = "macos") {
        "libnarrow.dylib"
    } else {
        "libnarrow.so"
    };
    let mut cc = Command::new(toolchain::host_cc().expect("a C compiler is installed"));

    cc.args(["-shared", "-fPIC", "-O2", "narrow.c", "-o", library]);

    if cfg!(target_os = "macos") {
        cc.arg("-Wl,-install_name,@rpath/libnarrow.dylib");
    }

    let output = cc.current_dir(&dir).output().expect("a C compiler");

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let expected = "241 -15 57073 -8463 1\n-15 48836\n241 -15\n";
    let output = llvm_run(&dir.join("narrow.jai"), &dir, "narrow").unwrap();

    assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
    direct_runs(&dir, &[("narrow", expected)]);
}
