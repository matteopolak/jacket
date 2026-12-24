//! `jacket lint` leaves the linter's notes to `jailint`, which prints them itself, and reports a
//! configuration error once, itself, before it starts `jailint`.
// Unix only: the stand-in `jailint` is a shell script.
#![cfg(unix)]
use std::path::PathBuf;
use std::process::{Command, Output};

use test_support::TempDir;

/// Run `jacket lint` in a project with `config` as its `jacket.toml`, beside a stand-in `jailint`
/// that prints one note.
fn lint(name: &str, config: &str) -> Output {
    let root = TempDir::new(name);
    let bin = root.join("bin");

    std::fs::create_dir_all(&bin).expect("create the archive directory");
    let jacket = bin.join("jacket");

    test_support::program::copy(env!("CARGO_BIN_EXE_jacket"), &jacket);
    let stand_in = bin.join("jailint");

    test_support::program::write(
        &stand_in,
        "#!/bin/sh\necho 'jailint: warning: note from the linter' >&2\n",
    );
    let project: PathBuf = root.join("project");

    std::fs::create_dir_all(&project).expect("create the project");
    std::fs::write(project.join("jacket.toml"), config).expect("write config");
    Command::new(&jacket)
        .arg("lint")
        .current_dir(&project)
        .output()
        .expect("start jacket")
}

#[test]
fn lint_prints_each_note_once() {
    let out = lint("jacket-test-lint-notes", "[lint]\nmax-nesting = 3\n");
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert_eq!(
        stderr.matches("note from the linter").count(),
        1,
        "{stderr}"
    );
    assert!(stderr.starts_with("jailint:"), "{stderr}");
}

#[test]
fn lint_reports_an_unknown_setting_once() {
    let out = lint("jacket-test-lint-unknown", "[lint]\nmax-nestng = 3\n");
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert_eq!(stderr.matches("max-nestng").count(), 1, "{stderr}");
    assert!(stderr.starts_with("error:"), "{stderr}");
    assert!(
        stderr.contains("did you mean `lint.max-nesting`?"),
        "{stderr}"
    );
    assert!(!stderr.contains("note from the linter"), "{stderr}");
    assert!(!out.status.success());
}
