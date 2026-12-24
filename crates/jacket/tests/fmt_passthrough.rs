//! `jacket fmt` starts `jaifmt` with the arguments as written and its exit status, and reads no
//! configuration itself.
// Unix only: the stand-in `jaifmt` is a shell script.
#![cfg(unix)]
use std::path::{Path, PathBuf};
use std::process::Command;

use test_support::TempDir;

/// A copy of `jacket` in `root`, beside a `jaifmt` that prints its arguments one per line and the
/// working directory, then exits with 1.
fn jacket_beside_a_stand_in(root: &Path) -> PathBuf {
    let bin = root.join("bin");

    std::fs::create_dir_all(&bin).expect("create the archive directory");
    let jacket = bin.join("jacket");

    test_support::program::copy(env!("CARGO_BIN_EXE_jacket"), &jacket);
    test_support::program::write(
        bin.join("jaifmt"),
        "#!/bin/sh\nfor a in \"$@\"; do echo \"arg:$a\"; done\npwd\nexit 1\n",
    );

    jacket
}

#[test]
fn fmt_forwards_every_argument_and_the_exit_status() {
    let root = TempDir::new("jacket-test-fmt-passthrough");
    let jacket = jacket_beside_a_stand_in(&root);
    let project = root.join("project");

    std::fs::create_dir_all(project.join("src")).expect("create the project");
    // A setting jacket would refuse: the passthrough leaves it to `jaifmt`.
    std::fs::write(project.join("jacket.toml"), "[format]\nindent-width = 99\n")
        .expect("write config");
    let out = Command::new(&jacket)
        .args([
            "fmt",
            "--check",
            "--set",
            "max-width=80",
            "src",
            "--config",
            "x.toml",
        ])
        .current_dir(project.join("src"))
        .output()
        .expect("start jacket");
    let stdout = String::from_utf8_lossy(&out.stdout);

    assert_eq!(out.status.code(), Some(1), "{stdout}");
    assert!(
        stdout.starts_with(
            "arg:--check\narg:--set\narg:max-width=80\narg:src\narg:--config\narg:x.toml\n"
        ),
        "{stdout}"
    );
    assert!(stdout.trim_end().ends_with("/project/src"), "{stdout}");
}

/// `jaifmt` finds the settings of each file, so a path below a workspace's root is formatted as its
/// member says and not with settings `jacket` picked for the folder it started in.
#[test]
fn fmt_picks_no_settings_in_a_workspace() {
    let root = TempDir::new("jacket-test-fmt-workspace");
    let jacket = jacket_beside_a_stand_in(&root);
    let member = root.join("space/lib");

    std::fs::create_dir_all(&member).expect("create the member");
    std::fs::write(
        root.join("space/jacket.toml"),
        "[workspace]\nmembers = [\"lib\"]\n[workspace.format]\nindent-width = 2\n",
    )
    .expect("write the root's config");
    std::fs::write(
        member.join("jacket.toml"),
        "[format]\nmax-width = 90\nignore = [\"gen\"]\n",
    )
    .expect("write the member's config");

    for (folder, path) in [("space", "lib/a.jai"), ("space/lib", "a.jai")] {
        let out = Command::new(&jacket)
            .args(["fmt", path])
            .current_dir(root.join(folder))
            .output()
            .expect("start jacket");
        let stdout = String::from_utf8_lossy(&out.stdout);

        assert!(
            stdout.starts_with(&format!("arg:{path}\n/")),
            "{folder}: {stdout}"
        );
        assert!(out.stderr.is_empty(), "{folder}: {out:?}");
    }
}
