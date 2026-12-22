//! Tests run at once and finish in any order; the failures `jacket test` prints at the end follow
//! the order the tests are written in, so two runs with the same failures print the same report.
use std::path::Path;
use std::process::Command;

use test_support::{TempDir, toolchain};

/// The first test outlasts the second, which starts at the same time.
const TESTS: &str = r#"#import "Basic";
#import "Extensions/Testing";

finishes_last :: () { sleep_milliseconds(400); expect(false); } @test
finishes_first :: () { expect(false); } @test
"#;

#[test]
fn failures_are_reported_in_the_order_the_tests_are_written() {
    let _ = toolchain::paired_jaic(Path::new(env!("CARGO_BIN_EXE_jacket")));
    let root = TempDir::new("jacket-failure-order");
    let project = root.join("Lib");

    std::fs::create_dir_all(project.join("tests")).unwrap();
    std::fs::write(
        project.join("jacket.toml"),
        "[project]\nentry = [\"module.jai\"]\n\n[test]\njobs = 2\n",
    )
    .unwrap();
    std::fs::write(project.join("module.jai"), "").unwrap();
    std::fs::write(project.join("tests/lib.jai"), TESTS).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_jacket"))
        .arg("test")
        .current_dir(&project)
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .output()
        .expect("start jacket");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let reported: Vec<&str> = text
        .lines()
        .filter(|line| line.ends_with("(FAIL)"))
        .filter_map(|line| line.split_whitespace().next())
        .collect();

    assert_eq!(reported, ["finishes_last", "finishes_first"], "{text}");
}
