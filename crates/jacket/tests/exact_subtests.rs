//! `--exact` with several subtests of one test runs each of them, not only the first one named.
use std::path::Path;
use std::process::Command;

use test_support::{TempDir, toolchain};

const PROGRAM: &str = r#"#import "Basic";
#import "Extensions/Testing";

three :: (t: *Test) {
    run(t, "a", (t: *Test) { print("ran a\n"); });
    run(t, "b", (t: *Test) { print("ran b\n"); });
    run(t, "c", (t: *Test) { print("ran c\n"); });
} @test
"#;

#[test]
fn exact_runs_every_named_subtest_of_a_test() {
    if toolchain::jaic_beside(Path::new(env!("CARGO_BIN_EXE_jacket"))).is_none() {
        return;
    }

    let project = TempDir::new("jacket-exact-subtests");
    let tests = project.join("tests");

    std::fs::create_dir_all(&tests).unwrap();
    std::fs::write(project.join("jacket.toml"), "[project]\n").unwrap();
    std::fs::write(tests.join("three.jai"), PROGRAM).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_jacket"))
        .args([
            "test",
            "--interp",
            "--no-doc",
            "--no-capture",
            "--exact",
            "three/a",
            "three/c",
        ])
        .current_dir(&project)
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .output()
        .expect("start jacket");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    assert!(out.status.success(), "{text}");
    assert!(text.contains("ran a"), "{text}");
    assert!(text.contains("ran c"), "{text}");
    assert!(!text.contains("ran b"), "{text}");
}
