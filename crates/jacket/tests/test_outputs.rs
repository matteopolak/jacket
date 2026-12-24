//! What `jacket test` was asked for beyond the run: a job count larger than the tests.
use std::path::Path;
use std::process::{Command, Output};

use test_support::{TempDir, toolchain};

fn test(project: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_jacket"))
        .arg("test")
        .args(args)
        .current_dir(project)
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .env("JACKET_NO_UPDATE_CHECK", "1")
        .output()
        .expect("start jacket")
}

#[test]
fn more_jobs_than_tests_start_no_more_threads() {
    let _ = toolchain::paired_jaic(Path::new(env!("CARGO_BIN_EXE_jacket")));
    let root = TempDir::new("jacket-test-outputs");

    root.write("jacket.toml", "");
    root.write("tests/a.jai", "one :: () {} @test\n");

    // A thread per job would be more than any system starts.
    let many = test(&root, &["-j", "1000000000"]);

    assert!(many.status.success(), "{many:?}");
}
