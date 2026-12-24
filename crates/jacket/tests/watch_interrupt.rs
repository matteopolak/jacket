//! Ctrl-C while `jacket watch` is building ends it without calling the build a failure.
// Unix only: the test interrupts a process group and reads the status a signal gives. On Windows
// a console event ends `jacket` at once, with no status or message of its own.
#![cfg(unix)]

use std::io::{BufRead, BufReader, Read};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

use test_support::{TempDir, toolchain};

#[test]
fn an_interrupted_build_is_not_reported_as_failed() {
    let jacket = Path::new(env!("CARGO_BIN_EXE_jacket"));
    let _ = toolchain::paired_jaic(jacket);
    let dir = TempDir::new("jacket-watch-interrupt");

    dir.write(
        "main.jai",
        "#import \"Basic\";\n#run { print(\"building\\n\"); sleep_milliseconds(60000); }\n\
         main :: () {}\n",
    );
    let mut watch = Command::new(jacket)
        .args(["watch", "main.jai"])
        .current_dir(dir.path())
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        // A group of its own, so the interrupt reaches it and the compiler as Ctrl-C would.
        .process_group(0)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut first = String::new();

    BufReader::new(watch.stdout.take().unwrap())
        .read_line(&mut first)
        .unwrap();
    assert_eq!(first, "building\n");
    let interrupted = Command::new("kill")
        .args(["-INT", "--", &format!("-{}", watch.id())])
        .status()
        .unwrap();

    assert!(interrupted.success());
    let status = watch.wait().unwrap();
    let mut said = String::new();

    watch.stderr.unwrap().read_to_string(&mut said).unwrap();
    assert_eq!(status.code(), Some(130), "{said}");
    assert!(!said.contains("the build failed"), "{said}");
}
