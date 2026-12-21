//! `--check-only --os linux` type-checks the tests of a module that only builds for Linux on any
//! host: nothing of those tests is compiled for the host.
//!
//! Ours: how `jacket test --check-only` picks the files it compiles for the host.
use std::path::Path;
use std::process::Command;

use test_support::toolchain;

#[test]
fn the_linux_modules_tests_check_for_linux_on_any_host() {
    let _ = toolchain::paired_jaic(Path::new(env!("CARGO_BIN_EXE_jacket")));
    let stdlib = test_support::repo::stdlib();
    let out = Command::new(env!("CARGO_BIN_EXE_jacket"))
        .args([
            "test",
            "--check-only",
            "--no-doc",
            "--os",
            "linux",
            "--path",
        ])
        .arg(stdlib.join("Linux"))
        .current_dir(&stdlib)
        .env("JAIC_STDLIB", &stdlib)
        .output()
        .expect("start jacket");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    assert!(out.status.success(), "{text}");
}
