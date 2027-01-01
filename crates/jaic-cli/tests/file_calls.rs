//! The sandbox's file calls answer as Linux's do: one program runs on the system (`-interp`) and in the sandbox
//! (`-os wasm`), and prints what every call gave.
//!
//! Only on Linux x86-64, whose records and numbers the sandbox uses for a wasm program.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use std::path::Path;

fn run(args: &[&str]) -> String {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file_calls.jai");
    // The program runs in its source's folder.
    let dir = test_support::tmp::TempDir::new("file-calls");
    let copy = dir.join("file_calls.jai");

    std::fs::copy(source, &copy).unwrap();

    let output = test_support::jaic!()
        .args(args)
        .arg("-interp")
        .arg(&copy)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn the_sandbox_answers_file_calls_as_linux_does() {
    assert_eq!(run(&["-os", "wasm"]), run(&[]));
}
