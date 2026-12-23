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

/// The tools written in Jai print through `Extensions/Args`, so the same holds for them: here `jaifmt`,
/// interpreted, with its help, its version and the source it formats from standard input.
#[cfg(target_os = "linux")]
#[test]
fn a_jai_tool_fails_when_its_output_cannot_be_written() {
    use std::io::Write as _;
    use std::process::{Command, Stdio};

    let jaifmt = test_support::repo::root().join("jaifmt/main.jai");

    for args in [["--help"], ["--version"], ["--stdin"]] {
        let full = std::fs::OpenOptions::new()
            .write(true)
            .open("/dev/full")
            .unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_jaic"))
            .args(["-interp", "-quiet"])
            .arg(&jaifmt)
            .arg("--")
            .args(args)
            .env("JAIC_STDLIB", test_support::repo::stdlib())
            .stdin(Stdio::piped())
            .stdout(full)
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();

        // Only `--stdin` reads it; the others may have gone before it is written.
        let _ = child.stdin.take().unwrap().write_all(b"a::1;\n");
        let output = child.wait_with_output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);

        assert_eq!(output.status.code(), Some(2), "{args:?}: {stderr}");
        assert!(
            stderr.contains("cannot write to standard output"),
            "{args:?}: {stderr}"
        );
    }
}
