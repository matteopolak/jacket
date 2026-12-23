//! A program that joined `stop_with_parent` takes the programs it started with it when it is killed.
// Ours: the job object that stops a build's compiler when `jacket` is ended from Task Manager.
#![cfg(windows)]
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use jacket_config::env::TEST_STOP_WITH_PARENT_HELPER as HELPER;

/// Run by the test below as a program of its own: it starts a long-lived child, names it, and waits.
#[test]
fn helper_that_starts_a_child() {
    if HELPER.os().is_none() {
        return;
    }

    jaic_toolchain::stop_with_parent::install();

    let mut child = Command::new("ping")
        .args(["-n", "120", "127.0.0.1"])
        .stdout(Stdio::null())
        .spawn()
        .expect("start ping");

    // libtest has written this test's name without ending the line.
    println!("\nchild {}", child.id());
    std::thread::sleep(Duration::from_secs(120));
    // Reached only when nobody killed this program.
    let _ = child.wait();
}

fn running(pid: u32) -> bool {
    let out = Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH"])
        .output()
        .expect("run tasklist");

    // `tasklist` writes the image name as `PING.EXE`.
    String::from_utf8_lossy(&out.stdout)
        .to_ascii_lowercase()
        .contains("ping.exe")
}

#[test]
fn a_killed_program_takes_its_children_with_it() {
    if HELPER.os().is_some() {
        return;
    }

    let mut helper = Command::new(std::env::current_exe().unwrap())
        .args([
            "helper_that_starts_a_child",
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(HELPER.name, "1")
        .stdout(Stdio::piped())
        .spawn()
        .expect("start the helper");
    let mut reader = std::io::BufReader::new(helper.stdout.take().unwrap());
    let mut pid = None;

    for _ in 0..50 {
        let mut line = String::new();

        if std::io::BufRead::read_line(&mut reader, &mut line).unwrap() == 0 {
            break;
        }

        if let Some(number) = line.trim().strip_prefix("child ") {
            pid = number.parse::<u32>().ok();
            break;
        }
    }

    let pid = pid.expect("the helper never named its child");

    assert!(running(pid));
    helper.kill().unwrap();
    let _ = helper.wait();

    let started = Instant::now();

    while running(pid) && started.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(200));
    }

    assert!(
        !running(pid),
        "the child outlived the program that started it"
    );
}
