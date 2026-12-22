//! `--check-only --os linux` type-checks the tests of a module that only builds for Linux on any
//! host: nothing of those tests is compiled for the host.
//!
//! Ours: how `jacket test --check-only` picks the files it compiles for the host.
use std::path::Path;
use std::process::Command;

use test_support::toolchain;

#[test]
fn the_linux_modules_tests_check_for_linux_on_any_host() {
    let _ = toolchain::paired_jaic(Path::new(env!("CARGO_BIN_EXE_jacket")));
    let stdlib = test_support::repo::stdlib();
    let out = Command::new(env!("CARGO_BIN_EXE_jacket"))
        .args([
            "test",
            "--check-only",
            "--no-doc",
            "--os",
            "linux",
            "--path",
        ])
        .arg(stdlib.join("Linux"))
        .current_dir(&stdlib)
        .env("JAIC_STDLIB", &stdlib)
        .output()
        .expect("start jacket");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    assert!(out.status.success(), "{text}");
}

/// A unit test file of a module that asserts its operating system is checked for the target of `--os`, not for the
/// host that lists it: the host's flags make the module's own `#assert` fail.
#[test]
fn a_unit_test_of_another_systems_module_checks_for_that_system() {
    let _ = toolchain::paired_jaic(Path::new(env!("CARGO_BIN_EXE_jacket")));
    let (target, tag) = if cfg!(target_os = "linux") {
        ("macos", "MACOS")
    } else {
        ("linux", "LINUX")
    };
    let module = test_support::TempDir::new("jacket-os-module");
    let files = [
        (
            "module.jai",
            format!(
                "#assert OS == .{tag}, \"this module is for {target}\";\nanswer :: () -> int {{ return 42; }}\n"
            ),
        ),
        (
            "tests/answer.jai",
            "#import \"Extensions/Testing\";\n#load \"../module.jai\";\n\
             the_answer_is_known :: (t: *Test) { expect(answer() == 42); } @test\n"
                .to_string(),
        ),
    ];

    for (name, text) in files {
        let path = module.join(name);

        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    let stdlib = test_support::repo::stdlib();
    let out = Command::new(env!("CARGO_BIN_EXE_jacket"))
        .args(["test", "--check-only", "--no-doc", "--os", target, "--path"])
        .arg(&*module)
        .current_dir(&*module)
        .env("JAIC_STDLIB", &stdlib)
        .output()
        .expect("start jacket");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    assert!(out.status.success(), "{text}");
    assert!(text.contains("the_answer_is_known"), "{text}");
}

/// A golden test marked `check_only` only type-checks, so a run for another target needs no runner for it.
#[test]
fn a_check_only_golden_test_of_another_system_runs_without_a_runner() {
    let _ = toolchain::paired_jaic(Path::new(env!("CARGO_BIN_EXE_jacket")));
    let (target, tag) = if cfg!(target_os = "linux") {
        ("macos", "MACOS")
    } else {
        ("linux", "LINUX")
    };
    let project = test_support::TempDir::new("jacket-os-golden");
    let golden = project.join("tests/types.jai");

    std::fs::create_dir_all(golden.parent().unwrap()).unwrap();
    std::fs::write(
        &golden,
        format!(
            "// test: only(.{tag}) check_only\n#assert OS == .{tag};\nmain :: () {{}}\n\n//= exit 0\n"
        ),
    )
    .unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_jacket"))
        .args(["test", "--os", target, "--path"])
        .arg(&*project)
        .current_dir(&*project)
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .output()
        .expect("start jacket");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    assert!(out.status.success(), "{text}");
    assert!(text.contains("1 passed"), "{text}");
}
