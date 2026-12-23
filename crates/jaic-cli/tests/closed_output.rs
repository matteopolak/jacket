//! The commands of `jaic` that only print.
// Ours: standard output may be gone or full.

/// A listing piped into a reader that leaves early (`| head`) is not a crash; a write that fails
/// for any other reason, such as a full disk, is an error.
#[cfg(unix)]
#[test]
fn a_listing_fails_only_when_the_write_itself_does() {
    use std::process::{Command, Stdio};

    for args in [&["-help"][..], &["-version"], &["-completions", "bash"]] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_jaic"))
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
            let output = Command::new(env!("CARGO_BIN_EXE_jaic"))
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
