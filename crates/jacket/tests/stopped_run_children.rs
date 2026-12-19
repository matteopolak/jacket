//! Stopping `jacket test` stops the compiler and the programs it started, not only itself.
// Ours: a run that is interrupted or killed must not leave a compiler allocating in the background.
#![cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use test_support::TempDir;

/// A compiler that records its process id and then runs for a minute.
const COMPILER: &str = r"#!/usr/bin/env python3
import os, pathlib, sys, time
args = sys.argv[1:]
if '-print_stdlib' not in args and '-version' not in args:
    pathlib.Path(os.environ['PID_FILE']).write_text(str(os.getpid()))
    time.sleep(60)
";

const TEST: &[&str] = &["test", "--no-doc", "--interp"];

fn alive(pid: i32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Waits up to `limit` for `done`, polling.
fn wait_for(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let started = Instant::now();

    while started.elapsed() < limit {
        if done() {
            return true;
        }

        std::thread::sleep(Duration::from_millis(50));
    }

    done()
}

fn run_and_stop(command: &[&str], signal: &str) {
    let project = TempDir::new("jacket-stopped-run");

    std::fs::create_dir_all(project.join("tests")).unwrap();
    std::fs::create_dir_all(project.join("stdlib/prelude")).unwrap();
    std::fs::write(project.join("stdlib/prelude/module.jai"), "").unwrap();
    std::fs::write(project.join("jacket.toml"), "[project]\n").unwrap();
    std::fs::write(project.join("main.jai"), "main :: () {}\n").unwrap();
    std::fs::write(
        project.join("tests/slow.jai"),
        "main :: () {}\n\n//= stdout\n",
    )
    .unwrap();

    let compiler = project.join("jaic");
    let jacket = project.join("jacket");
    let pid_file = project.join("compiler.pid");

    std::fs::write(&compiler, COMPILER).unwrap();
    std::fs::set_permissions(&compiler, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::copy(env!("CARGO_BIN_EXE_jacket"), &jacket).unwrap();

    let mut run = Command::new(&jacket)
        .args(command)
        .current_dir(&project)
        .env("JAIC_STDLIB", project.join("stdlib"))
        .env("PID_FILE", &pid_file)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("start jacket");
    let mut pid = None;

    wait_for(Duration::from_secs(60), || {
        pid = std::fs::read_to_string(&pid_file)
            .ok()
            .and_then(|text| text.trim().parse::<i32>().ok());
        pid.is_some()
    });

    let pid = pid.expect("the compiler never started");

    assert!(alive(pid));
    Command::new("kill")
        .args(["-s", signal, &run.id().to_string()])
        .status()
        .unwrap();
    let _ = run.wait();

    let stopped = wait_for(Duration::from_secs(10), || !alive(pid));

    if !stopped {
        let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
    }

    assert!(stopped, "the compiler outlived `jacket test` ({signal})");
}

#[test]
fn a_terminated_run_stops_its_compiler() {
    run_and_stop(TEST, "TERM");
}

#[test]
fn an_interrupted_run_stops_its_compiler() {
    run_and_stop(TEST, "INT");
}

#[test]
fn a_hung_up_run_stops_its_compiler() {
    run_and_stop(TEST, "HUP");
}

#[test]
fn a_terminated_build_stops_its_compiler() {
    run_and_stop(&["build"], "TERM");
}
