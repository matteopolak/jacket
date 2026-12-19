//! A top-level `#if #exists(name)` of a name nothing declares does not stop `jacket test` from
//! finishing: the test's own errors are reported, and a program without errors runs.
// Ours: a `jacket test` build waits for names a build program may add, and must decide it can add none.
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use test_support::{TempDir, process, toolchain};

/// The test program of each case, and the text the run must print (empty when the tests pass).
const CASES: &[(&str, &str)] = &[
    // The program of the report: a local procedure, then a type error.
    (
        "#if #exists(NON_EXISTENT_FLAG) {}\n\ntest_oom :: () {\n    inner :: () -> s32 { return 1; }\n    _ = inner();\n    bad: s32 = \"x\";\n} @test\n",
        "error[type-mismatch]",
    ),
    // No local procedure.
    (
        "#if #exists(NON_EXISTENT_FLAG) {}\n\ntest_oom :: () {\n    bad: s32 = \"x\";\n} @test\n",
        "error[type-mismatch]",
    ),
    // A different error after the local procedure.
    (
        "#if #exists(NON_EXISTENT_FLAG) {}\n\ntest_oom :: () {\n    inner :: () -> s32 { return 1; }\n    _ = inner();\n    bad: s32 = missing_name;\n} @test\n",
        "error[unknown-identifier]",
    ),
    // The condition negated, with a declaration in its arm, and the error in a helper.
    (
        "#if !#exists(NON_EXISTENT_FLAG) { flag :: 1; }\n\nhelper :: () { inner :: () -> s32 { return 1; } _ = inner(); bad: s32 = \"x\"; }\n\ntest_oom :: () { helper(); } @test\n",
        "error[type-mismatch]",
    ),
    // No error: the test runs.
    (
        "#import \"Basic\";\n#if #exists(NON_EXISTENT_FLAG) {} else { flag :: 1; }\n\ntest_ok :: () {\n    inner :: () -> s32 { return 1; }\n    assert(inner() == 1);\n} @test\n",
        "",
    ),
];

fn project(program: &str) -> TempDir {
    let project = TempDir::new("jacket-exists-in-tests");

    std::fs::create_dir_all(project.join("tests")).unwrap();
    std::fs::write(project.join("jacket.toml"), "[project]\n").unwrap();
    std::fs::write(project.join("tests/bug.jai"), program).unwrap();
    project
}

#[test]
fn an_exists_of_a_missing_name_leaves_the_tests_errors_reported() {
    let _ = toolchain::paired_jaic(Path::new(env!("CARGO_BIN_EXE_jacket")));

    for (program, expected) in CASES {
        let project = project(program);
        let output = process::output_within(
            Command::new(env!("CARGO_BIN_EXE_jacket"))
                .args(["test", "--no-doc"])
                .current_dir(&project)
                .env("JAIC_STDLIB", test_support::repo::stdlib()),
            Duration::from_secs(120),
        )
        .unwrap_or_else(|| panic!("`jacket test` did not finish for:\n{program}"));
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );

        if expected.is_empty() {
            assert!(output.status.success(), "{program}\n{text}");
        } else {
            assert_eq!(output.status.code(), Some(2), "{program}\n{text}");
            assert!(text.contains(expected), "{program}\n{text}");
        }
    }
}
