//! A prerequisite `jaic` cannot find ends the build before any work, with an `error:` that names
//! it and a `note:` with the next step.

use test_support::TempDir;

#[test]
fn a_missing_standard_library_names_the_variable_that_fixes_it() {
    let dir = TempDir::new("missing-stdlib");

    std::fs::write(dir.join("hello.jai"), "main :: () {}\n").unwrap();
    let output = test_support::jaic!()
        .args(["-check", "hello.jai"])
        .current_dir(&dir)
        .env("JAIC_STDLIB", dir.join("nowhere"))
        .output()
        .unwrap();

    assert!(!output.status.success());
    let text = String::from_utf8_lossy(&output.stderr);

    assert!(
        text.contains("error[cli-failure]: cannot find the standard library"),
        "{text}"
    );
    assert!(text.contains("\nnote: keep the `stdlib` folder"), "{text}");
    assert!(text.contains("JAIC_STDLIB"), "{text}");
}

/// A `jaic` built from this checkout reads the checkout's `stdlib/` with `JAIC_STDLIB` unset,
/// wherever it runs from.
#[test]
fn a_source_build_finds_the_checkouts_stdlib_without_jaic_stdlib() {
    let dir = TempDir::new("source-stdlib");

    std::fs::write(
        dir.join("hello.jai"),
        "#import \"Basic\";\nmain :: () { print(\"hello\\n\"); }\n",
    )
    .unwrap();
    let printed = test_support::jaic!()
        .arg("-print_stdlib")
        .current_dir(&dir)
        .env_remove("JAIC_STDLIB")
        .output()
        .unwrap();

    assert!(printed.status.success(), "{printed:?}");
    assert_eq!(
        std::fs::canonicalize(String::from_utf8_lossy(&printed.stdout).trim()).unwrap(),
        // Both sides spelled the same way: Windows canonical paths start with `\\?\`.
        std::fs::canonicalize(test_support::repo::stdlib()).unwrap()
    );
    let run = test_support::jaic!()
        .args(["hello.jai", "-interp"])
        .current_dir(&dir)
        .env_remove("JAIC_STDLIB")
        .output()
        .unwrap();

    assert!(run.status.success(), "{run:?}");
    assert!(
        String::from_utf8_lossy(&run.stdout).contains("hello"),
        "{run:?}"
    );
}

/// `jacket run` learns where the executable went from `JAIC_REPORT_EXE`; a report that cannot be
/// written fails the build, so the caller never runs an older program.
#[cfg(feature = "llvm")]
#[test]
fn an_executable_report_that_cannot_be_written_fails_the_build() {
    let dir = TempDir::new("report-exe");

    std::fs::write(dir.join("hello.jai"), "main :: () {}\n").unwrap();
    // A folder cannot be appended to.
    std::fs::create_dir_all(dir.join("report")).unwrap();
    let output = test_support::jaic!()
        .args(["hello.jai", "-exe", "hello"])
        .current_dir(&dir)
        .env("JAIC_REPORT_EXE", dir.join("report"))
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stderr);

    assert!(!output.status.success(), "{text}");
    assert!(
        text.contains("cannot record the executable in") && text.contains("JAIC_REPORT_EXE"),
        "{text}"
    );
}

/// In a source checkout `just build` makes the libraries the standard library binds, so a
/// link that misses one names it, as a `-interp` run does.
#[cfg(feature = "llvm")]
#[test]
fn a_library_a_checkout_has_not_built_names_the_command_that_builds_it() {
    let dir = TempDir::new("unbuilt-library");
    let module = dir.join("stdlib/Unbuilt");

    std::fs::create_dir_all(&module).unwrap();
    std::fs::write(dir.join("Justfile"), "").unwrap();
    std::fs::write(
        module.join("main.jai"),
        "lib :: #library \"runtime/unbuilt_helper\";\n\
         unbuilt_helper :: () #foreign lib;\n\
         main :: () { unbuilt_helper(); }\n",
    )
    .unwrap();
    let output = test_support::jaic!()
        .args(["main.jai", "-exe", "program"])
        .current_dir(&module)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stderr);

    assert!(!output.status.success(), "{text}");
    assert!(text.contains("unbuilt_helper"), "{text}");
    assert!(text.contains("`just build`"), "{text}");
}
