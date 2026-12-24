//! Ours: `tools/ci/cross_roots.sh` runs each root of a roots file under the runner and fails when
//! one of them does.
#![cfg(unix)]

use std::path::Path;
use std::process::Command;

use test_support::TempDir;

fn run(roots: &str) -> (bool, String) {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = TempDir::new(&format!("cross-roots-{}", std::process::id()));
    let stub = dir.join("jacket");
    let log = dir.join("calls.txt");

    test_support::program::write(
        &stub,
        format!(
            "#!/bin/sh\nprintf '%s|' \"$(basename \"$PWD\")\" >> '{log}'\nprintf '[%s]' \"$@\" >> '{log}'\necho >> '{log}'\n[ \"$FAIL_ROOT\" != \"$(basename \"$PWD\")\" ]\n",
            log = log.display()
        ),
    );
    std::fs::write(dir.join("roots.txt"), roots).unwrap();

    for root in ["Alpha", "Beta", "Gamma"] {
        std::fs::create_dir_all(dir.join("stdlib").join(root)).unwrap();
    }

    let status = Command::new("bash")
        .arg(repo.join("tools/ci/cross_roots.sh"))
        .arg(dir.join("roots.txt"))
        .arg("qemu-test -L /sysroot")
        .arg("test-triple")
        .env("JACKET", &stub)
        .env("FAIL_ROOT", "Gamma")
        .current_dir(dir.join("stdlib"))
        .status()
        .unwrap();

    (
        status.success(),
        std::fs::read_to_string(&log).unwrap_or_default(),
    )
}

#[test]
fn every_root_runs_under_the_runner() {
    let (ok, calls) = run("# header\nAlpha\nBeta\n");

    assert!(ok, "{calls}");
    assert_eq!(
        calls,
        "Alpha|[test][--runner][qemu-test -L /sysroot][--][-target][test-triple]\n\
         Beta|[test][--runner][qemu-test -L /sysroot][--][-target][test-triple]\n"
    );
}

#[test]
fn a_failing_root_fails_the_run_after_the_others() {
    let (ok, calls) = run("Alpha\nGamma\nBeta\n");

    assert!(!ok, "{calls}");
    assert!(
        calls.contains("Gamma|") && calls.contains("Beta|"),
        "{calls}"
    );
}
