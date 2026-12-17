//! `jacket version` ends quietly when the reader of its output has gone, as with `jacket version | grep -q jacket`.
// Ours: a reader that leaves early must not turn the rest of the output into a panic.
#![cfg(unix)]
use std::process::{Command, Stdio};

#[test]
fn version_ends_without_a_panic_when_nothing_reads_its_output() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_jacket"))
        .arg("version")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    // Closing the read end before the first line is written is what a reader that exits early does.
    drop(child.stdout.take());

    let output = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(!stderr.contains("panicked"), "{stderr}");
}
