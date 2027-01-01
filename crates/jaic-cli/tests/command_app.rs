//! A metaprogram that writes an application's serializers and command table from its notes, builds
//! a second program that runs the commands, and refuses a command it cannot call
//! (`tests/compiler/command-app`).
use std::process::Command;

use test_support::TempDir;

const BUILD: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/compiler/command-app/build.jai"
);

const EXPECTED: &str = include_str!("../../../tests/compiler/command-app/expected.txt");

#[test]
fn a_metaprogram_writes_an_application_and_its_runner() {
    let dir = TempDir::new("cli-command-app");
    let build = test_support::jaic!()
        .arg(BUILD)
        .arg("-exe")
        .arg(dir.join("driver"))
        .arg("-")
        .arg(&*dir)
        .output()
        .unwrap();

    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );

    let runner = Command::new(
        dir.join("runner")
            .with_extension(std::env::consts::EXE_EXTENSION),
    )
    .output()
    .unwrap();

    assert!(
        runner.status.success(),
        "{}",
        String::from_utf8_lossy(&runner.stderr)
    );

    let output = [build.stdout, runner.stdout].concat();

    // A checkout on Windows may end the lines of the expected file with `\r\n` too.
    assert_eq!(
        String::from_utf8(output).unwrap().replace("\r\n", "\n"),
        EXPECTED.replace("\r\n", "\n")
    );
}

#[test]
fn a_metaprogram_refuses_a_command_at_its_position() {
    let dir = TempDir::new("cli-command-app-refused");
    let build = test_support::jaic!()
        .arg(BUILD)
        .arg("-exe")
        .arg(dir.join("driver"))
        .arg("-")
        .arg(&*dir)
        .arg("bad")
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&build.stderr).replace('\\', "/");

    assert!(!build.status.success());
    assert!(
        errors.contains("command-app/app/bad.jai:7:1: error: the command `count_to` takes something other than one string"),
        "{errors}"
    );
}
