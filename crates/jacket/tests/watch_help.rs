//! `jacket watch --help` answers and ends: help builds nothing, so there is nothing to watch.

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

use test_support::{TempDir, toolchain};

/// Runs `jacket watch` with `args` until it ends or says it is waiting, which stops it. Returns
/// whether it went on to watch.
fn watches(args: &[&str]) -> bool {
    let jacket = Path::new(env!("CARGO_BIN_EXE_jacket"));
    let _ = toolchain::paired_jaic(jacket);
    let dir = TempDir::new("jacket-watch-help");

    dir.write("main.jai", "main :: () {}\n");
    let mut watch = Command::new(jacket)
        .arg("watch")
        .args(args)
        .current_dir(dir.path())
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let waiting = BufReader::new(watch.stderr.take().unwrap())
        .lines()
        .any(|line| line.unwrap().contains("waiting for a .jai file"));

    if waiting {
        watch.kill().unwrap();
    }

    let status = watch.wait().unwrap();

    assert!(waiting || status.success(), "{args:?}: {status}");
    waiting
}

#[test]
fn asking_watch_about_the_compiler_does_not_start_watching() {
    for flag in ["-help", "--help", "-h", "-version", "--version", "-V"] {
        assert!(!watches(&[flag]), "{flag}");
    }
}

#[test]
fn a_program_argument_named_help_leaves_watch_watching() {
    assert!(watches(&["main.jai", "-", "-help"]));
}
