//! Native test builds include the lines their compile-time generators ran.
use installed::{archive, jacket, scratch};

use crate::installed;

#[test]
fn unit_test_coverage_includes_compile_time_generators() {
    if cfg!(windows) {
        test_support::toolchain::skip("native coverage is supported on macOS and Linux hosts only");
        return;
    }

    if test_support::toolchain::require("llvm-dwarfdump").is_none() {
        return;
    }

    let root = scratch("compile-coverage");
    let exe = archive(&root);
    let project = root.join("project");

    std::fs::create_dir_all(project.join("tests")).unwrap();
    std::fs::write(
        project.join("module.jai"),
        "compute :: () -> int { return 42; }\n",
    )
    .unwrap();
    std::fs::write(
        project.join("tests/check.jai"),
        "#import \"Extensions/Testing\";\n#import \"project\";\nVALUE :: #run compute();\ncheck :: () { expect(VALUE == 42); } @test\n",
    )
    .unwrap();
    let out = jacket(
        &exe,
        &project,
        &["test", "--coverage", "--coverage-out", "coverage.lcov"],
    );

    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let report = std::fs::read_to_string(project.join("coverage.lcov"))
        .unwrap()
        .replace('\\', "/");
    let own = report
        .split("end_of_record")
        .find(|record| record.contains("/module.jai\n"))
        .unwrap();

    assert!(
        own.lines()
            .any(|line| line.starts_with("DA:1,") && line != "DA:1,0"),
        "{own}"
    );
}

/// A statement after an `assert` runs as often as the assert: its line is covered, though the
/// block it starts has no counter of its own.
#[test]
fn a_line_after_an_assert_is_covered_when_it_runs() {
    if cfg!(windows) {
        test_support::toolchain::skip("native coverage is supported on macOS and Linux hosts only");
        return;
    }

    if test_support::toolchain::require("llvm-dwarfdump").is_none() {
        return;
    }

    let root = scratch("coverage-after-assert");
    let exe = archive(&root);
    let project = root.join("project");

    std::fs::create_dir_all(project.join("tests")).unwrap();
    std::fs::write(
        project.join("module.jai"),
        "#import \"Basic\";\nadd :: (p: *s64, v: s64) -> s64 {\n    assert(p != null);\n    x := v + 1;\n    p.* = x;\n    return x;\n}\n",
    )
    .unwrap();
    std::fs::write(
        project.join("tests/check.jai"),
        "#import \"Extensions/Testing\";\n#import \"project\";\ncheck :: () { a: s64; expect(add(*a, 3) == 4); } @test\n",
    )
    .unwrap();
    let out = jacket(
        &exe,
        &project,
        &["test", "--coverage", "--coverage-out", "coverage.lcov"],
    );

    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let report = std::fs::read_to_string(project.join("coverage.lcov"))
        .unwrap()
        .replace('\\', "/");
    let own = report
        .split("end_of_record")
        .find(|record| record.contains("/module.jai\n"))
        .unwrap();

    for line in 3..=6 {
        assert!(
            own.lines()
                .any(|l| l.starts_with(&format!("DA:{line},")) && !l.ends_with(",0")),
            "line {line} ran: {own}"
        );
    }
}

/// A test written beside the code is not the code under test: its lines are left out of the
/// report, and the code it runs is reported.
#[test]
fn the_lines_of_a_test_beside_the_code_are_not_reported() {
    if cfg!(windows) {
        test_support::toolchain::skip("native coverage is supported on macOS and Linux hosts only");
        return;
    }

    if test_support::toolchain::require("llvm-dwarfdump").is_none() {
        return;
    }

    let root = scratch("coverage-test-beside-code");
    let exe = archive(&root);
    let project = root.join("project");

    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(
        project.join("module.jai"),
        "#import \"Extensions/Testing\";\nadd :: (v: s64) -> s64 {\n    return v + 1;\n}\n\nadds :: () {\n    expect(add(1) == 2);\n} @test\n",
    )
    .unwrap();
    let out = jacket(
        &exe,
        &project,
        &["test", "--coverage", "--coverage-out", "coverage.lcov"],
    );

    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let report = std::fs::read_to_string(project.join("coverage.lcov"))
        .unwrap()
        .replace('\\', "/");
    let own = report
        .split("end_of_record")
        .find(|record| record.contains("/module.jai\n"))
        .unwrap_or_else(|| panic!("module.jai is reported: {report}"));
    let ran = |line: u32| {
        own.lines()
            .any(|l| l.starts_with(&format!("DA:{line},")) && !l.ends_with(",0"))
    };

    assert!(ran(3), "the code under test ran: {own}");

    for line in 6..=8 {
        assert!(
            !own.lines().any(|l| l.starts_with(&format!("DA:{line},"))),
            "line {line} of the test is not reported: {own}"
        );
    }
}

/// The lines a copy made by `fork` runs before it replaces itself with another program count: the
/// library starts programs that way, and the copy never reaches the exit that writes the report.
#[test]
fn lines_run_by_a_forked_copy_are_covered() {
    if cfg!(windows) {
        test_support::toolchain::skip("native coverage is supported on macOS and Linux hosts only");
        return;
    }

    if test_support::toolchain::require("llvm-dwarfdump").is_none() {
        return;
    }

    let root = scratch("coverage-forked-copy");
    let exe = archive(&root);
    let project = root.join("project");

    std::fs::create_dir_all(project.join("tests")).unwrap();
    std::fs::write(
        project.join("module.jai"),
        "libc :: #library,system \"c\";\nfork :: () -> s32 #foreign libc;\n_exit :: (code: s32) #foreign libc;\nwaitpid :: (pid: s32, status: *s32, options: s32) -> s32 #foreign libc;\nonly_in_the_copy :: () -> s64 {\n    x: s64 = 41;\n    x += 1;\n    return x;\n}\nrun_in_a_copy :: () {\n    pid := fork();\n    if pid == 0 {\n        only_in_the_copy();\n        _exit(0);\n    }\n    status: s32;\n    waitpid(pid, *status, 0);\n}\n",
    )
    .unwrap();
    std::fs::write(
        project.join("tests/check.jai"),
        "#import \"Extensions/Testing\";\n#import \"project\";\ncheck :: () { run_in_a_copy(); expect(true); } @test\n",
    )
    .unwrap();
    let out = jacket(
        &exe,
        &project,
        &["test", "--coverage", "--coverage-out", "coverage.lcov"],
    );

    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let report = std::fs::read_to_string(project.join("coverage.lcov"))
        .unwrap()
        .replace('\\', "/");
    let own = report
        .split("end_of_record")
        .find(|record| record.contains("/module.jai\n"))
        .unwrap();

    for line in 6..=8 {
        assert!(
            own.lines()
                .any(|l| l.starts_with(&format!("DA:{line},")) && !l.ends_with(",0")),
            "line {line} ran in the copy: {own}"
        );
    }
}
