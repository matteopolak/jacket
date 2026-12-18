//! Ours: `tools/ci/cross_roots.sh` runs each root of a roots file under the runner, and passes the
//! filter written after a root to `jacket test -E`, so a root can leave out the tests an emulator
//! cannot run correctly while the rest of the root still runs.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use test_support::TempDir;

fn run(roots: &str) -> (bool, String) {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = TempDir::new(&format!("cross-roots-{}", std::process::id()));
    let stub = dir.join("jacket");
    let log = dir.join("calls.txt");

    std::fs::write(
        &stub,
        format!(
            "#!/bin/sh\nprintf '%s|' \"$(basename \"$PWD\")\" >> '{log}'\nprintf '[%s]' \"$@\" >> '{log}'\necho >> '{log}'\n[ \"$FAIL_ROOT\" != \"$(basename \"$PWD\")\" ]\n",
            log = log.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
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
fn a_root_with_a_filter_runs_with_it_and_the_others_without() {
    let (ok, calls) = run("# header\nAlpha\nBeta\tnot test(/^(a|b)$/)\n");

    assert!(ok, "{calls}");
    assert_eq!(
        calls,
        "Alpha|[test][--runner][qemu-test -L /sysroot][--][-target][test-triple]\n\
         Beta|[test][-E][not test(/^(a|b)$/)][--runner][qemu-test -L /sysroot][--][-target][test-triple]\n"
    );
}

#[test]
fn a_failing_root_stops_the_run() {
    let (ok, calls) = run("Alpha\nGamma\nBeta\n");

    assert!(!ok, "{calls}");
    assert!(
        calls.contains("Gamma|") && !calls.contains("Beta|"),
        "{calls}"
    );
}
