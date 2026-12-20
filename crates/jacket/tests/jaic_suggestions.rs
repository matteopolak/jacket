//! What `jaic` suggests when `jacket` started it: `jacket` commands, since those are what the
//! user typed. Run directly, `jaic` still suggests `jaic` command lines.
use std::path::Path;
use std::process::Command;

use test_support::{TempDir, toolchain};

fn project() -> TempDir {
    let root = TempDir::new("jaic-suggestions");

    std::fs::write(
        root.join("jacket.toml"),
        "[package]\nname = \"toy\"\n[project]\nentry = [\"first.jai\"]\n",
    )
    .unwrap();
    std::fs::write(root.join("first.jai"), "main :: () {}\n").unwrap();
    root
}

fn stderr(command: &mut Command, root: &Path) -> String {
    let output = command
        .current_dir(root)
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .env("JAIC_DIAGNOSTICS", "plain")
        .env_remove("JACKET_DRIVER")
        .output()
        .unwrap();

    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn program_arguments_to_build_suggest_jacket_run() {
    let jacket = Path::new(env!("CARGO_BIN_EXE_jacket"));
    let _ = toolchain::paired_jaic(jacket);
    let root = project();
    let text = stderr(Command::new(jacket).args(["build", "--", "foo"]), &root);

    assert!(text.contains("help: use `jacket run -- ...`"), "{text}");
    assert!(
        text.contains("go after a lone `-`, as in `jacket build - release`"),
        "{text}"
    );
    assert!(!text.contains("jaic "), "{text}");
    assert!(!text.contains("/first.jai"), "{text}");
}

#[test]
fn plain_jaic_still_suggests_its_own_command_line() {
    let jaic = toolchain::paired_jaic(Path::new(env!("CARGO_BIN_EXE_jacket")));
    let root = project();
    let text = stderr(Command::new(jaic).args(["first.jai", "--", "foo"]), &root);

    assert!(
        text.contains("help: use `jaic first.jai -interp -- ...`"),
        "{text}"
    );
    assert!(text.contains("as in `jaic first.jai - release`"), "{text}");
}
