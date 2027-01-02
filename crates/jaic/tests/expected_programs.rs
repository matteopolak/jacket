//! `test_support::expect` itself: output is compared, and a failed expectation shows the program.
//!
//! Ours: jaic's own representations, checks and compile pipeline
use test_support::expect::Program;

#[test]
fn a_program_runs_with_its_output_and_exit_status() {
    Program::new(
        "#import \"Basic\";\n#run print(\"compiling\\n\");\nmain :: () { print(\"ran\\n\"); exit(3); }",
    )
    .runs()
    .prints("compiling\nran\n")
    .exits(3);
}

#[test]
fn compile_time_output_is_kept_by_the_sandbox() {
    Program::new("#import \"Basic\";\n#run print(\"compiling\\n\");\nmain :: () {}")
        .stdlib()
        .sandbox()
        .compiles()
        .printed("compiling\n");
}

/// What the panic of a failed expectation says.
fn failure(expectation: impl FnOnce() + std::panic::UnwindSafe) -> String {
    let panic = std::panic::catch_unwind(expectation).expect_err("the expectation must fail");

    panic
        .downcast_ref::<String>()
        .expect("a text panic")
        .clone()
}

#[test]
fn a_failed_expectation_shows_the_program_what_was_expected_and_what_happened() {
    let text = failure(|| {
        Program::new("main :: () { x := y; }").compiles();
    });

    for part in [
        "expected: the program compiles",
        "actual: rejected:",
        "unknown identifier `y`",
        "   1 | main :: () { x := y; }",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }

    let text = failure(|| {
        Program::new("main :: () {}").rejected();
    });

    assert!(text.contains("actual: it compiles"), "{text}");
    let text = failure(|| {
        Program::new("main :: () { x := y; }").rejected().at("x :=");
    });

    assert!(text.contains("expected: an error at \"x :=\""), "{text}");
}
