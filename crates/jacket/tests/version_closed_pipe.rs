//! What only prints (`version`, listings, completions) ends quietly when the reader of its output has
//! gone, as with `jacket version | grep -q jacket`, and fails when it cannot be written.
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

/// A listing piped into a reader that leaves early (`| head`) is not a crash; a write that fails
/// for any other reason, such as a full disk, is an error.
#[cfg(unix)]
#[test]
fn a_listing_fails_only_when_the_write_itself_does() {
    use std::process::{Command, Stdio};

    for args in [
        &["version"][..],
        &["explain"],
        &["completions", "bash"],
        &["completions", "bash", "--tool", "jaic"],
        &["toolchain", "list"],
    ] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_jacket"))
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();

        drop(child.stdout.take());

        let closed = child.wait_with_output().unwrap();
        let stderr = String::from_utf8_lossy(&closed.stderr);

        assert!(closed.status.success(), "{args:?}: {stderr}");
        assert!(!stderr.contains("panicked"), "{args:?}: {stderr}");

        if cfg!(target_os = "linux") {
            let full = std::fs::OpenOptions::new()
                .write(true)
                .open("/dev/full")
                .unwrap();
            let output = Command::new(env!("CARGO_BIN_EXE_jacket"))
                .args(args)
                .stdout(full)
                .output()
                .unwrap();
            let stderr = String::from_utf8_lossy(&output.stderr);

            assert_eq!(output.status.code(), Some(1), "{args:?}: {stderr}");
            assert!(
                stderr.contains("cannot write to standard output"),
                "{args:?}: {stderr}"
            );
        }
    }
}

/// clap's `--help` and `--version` report a full disk like every other listing.
#[cfg(target_os = "linux")]
#[test]
fn help_and_version_fail_when_they_cannot_be_written() {
    for args in [["--help"], ["-h"], ["--version"], ["-V"]] {
        let full = std::fs::OpenOptions::new()
            .write(true)
            .open("/dev/full")
            .unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_jacket"))
            .args(args)
            .stdout(full)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);

        assert_eq!(output.status.code(), Some(1), "{args:?}: {stderr}");
        assert!(
            stderr.contains("cannot write to standard output"),
            "{args:?}: {stderr}"
        );
    }
}
