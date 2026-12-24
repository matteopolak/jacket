//! `[toolchain] version`: a jacket of another release refuses to compile the project.
use std::process::Command;

use test_support::TempDir;

#[test]
fn every_command_that_compiles_refuses_a_project_pinned_to_another_release() {
    let dir = TempDir::new("toolchain-pin");

    dir.write("jacket.toml", "[toolchain]\nversion = \"0.0.1\"\n");
    dir.write("main.jai", "main :: () {}\n");
    dir.write("tests/a.jai", "one :: () {} @test\n");

    for args in [
        &["build"][..],
        &["test"][..],
        &["bench"][..],
        &["doc"][..],
        &["doc", "--out", "site"][..],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_jacket"))
            .current_dir(&*dir)
            .args(args)
            .env("JACKET_NO_UPDATE_CHECK", "1")
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);

        assert_eq!(output.status.code(), Some(2), "{args:?}: {errors}");
        assert!(
            errors.contains("asks for toolchain 0.0.1"),
            "{args:?}: {errors}"
        );
    }
}
