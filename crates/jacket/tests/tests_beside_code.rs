//! Ours: `jacket test` and `jacket bench` find `@test` and `@bench` procedures in every `.jai` file
//! of the project, beside the code they test, by their note and not by the folder they are in.
use std::path::Path;
use std::process::Command;

use test_support::{TempDir, toolchain};

fn project() -> TempDir {
    let _ = toolchain::paired_jaic(Path::new(env!("CARGO_BIN_EXE_jacket")));
    let project = TempDir::new("jacket-tests-beside-code");
    let files = [
        ("jacket.toml", "[project]\nentry = [\"src/main.jai\"]\n"),
        (
            "src/main.jai",
            "#import \"Basic\";\n#import \"Extensions/Testing\";\n#load \"foo.jai\";\n\
             #if TESTING { this_is_not_compiled_in_a_build(); }\n\
             main :: () { print(\"%\\n\", double(2)); }\n",
        ),
        (
            "src/foo.jai",
            "#import \"Extensions/Testing\";\ndouble :: (x: int) -> int { return x * 2; }\n\
             double_works :: (t: *Test) { expect(double(2) == 4); } @test\n\
             #if TESTING {\n    testing_is_on :: (t: *Test) { expect(TESTING); } @test\n}\n\
             // `@test` in a comment, and \"@test\" in a string, name nothing\n",
        ),
        (
            "util/module.jai",
            "#import \"Extensions/Testing\";\n#load \"inner.jai\";\n",
        ),
        (
            "util/inner.jai",
            "triple :: (x: int) -> int { return x * 3; }\n\
             triple_works :: (t: *Test) { expect(triple(2) == 6); } @test\n\
             triple_speed :: (b: *Bench) { for b black_box(triple(5)); } @bench @samples(3)\n",
        ),
        (
            "tests/top.jai",
            "#import \"Extensions/Testing\";\ntop_works :: (t: *Test) { expect(true); } @test\n",
        ),
        ("ignored/skipped.jai", "skipped_works :: () {} @test\n"),
        (".hidden/skipped.jai", "hidden_works :: () {} @test\n"),
        ("vendored/jacket.toml", "[project]\n"),
        ("vendored/skipped.jai", "vendored_works :: () {} @test\n"),
    ];

    for (name, text) in files {
        let path = project.join(name);

        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    std::fs::write(
        project.join("jacket.toml"),
        "[project]\nentry = [\"src/main.jai\"]\n[lint]\nexclude = [\"ignored/**\"]\n",
    )
    .unwrap();
    project
}

fn jacket(project: &Path, args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_jacket"))
        .args(args)
        .current_dir(project)
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .output()
        .expect("start jacket");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    (out.status.success(), text)
}

/// How many result lines name `name`: the `slowest:` list that follows a run repeats the names
/// of its longer tests and is not a second run.
fn runs_of(text: &str, name: &str) -> usize {
    text.lines()
        .filter(|line| {
            line.trim_start()
                .strip_prefix("+ ")
                .is_some_and(|rest| rest.split_whitespace().next() == Some(name))
        })
        .count()
}

#[test]
fn a_slow_test_in_the_slowest_list_is_not_counted_as_a_second_run() {
    let text = "  + triple_works                 1.34 s\n+ 4 passed in 1.44 s\n\nslowest:\n     1.340s triple_works\n";

    assert_eq!(runs_of(text, "triple_works"), 1);
}

#[test]
fn tests_beside_the_code_in_a_module_and_in_tests_each_run_once() {
    let project = project();
    let (ok, text) = jacket(&project, &["test", "--interp", "--no-doc"]);

    assert!(ok, "{text}");

    for name in ["double_works", "triple_works", "top_works", "testing_is_on"] {
        assert_eq!(runs_of(&text, name), 1, "{name}: {text}");
    }

    assert!(text.contains("4 passed"), "{text}");
    assert!(!text.contains("skipped_works"), "{text}");
    assert!(!text.contains("hidden_works"), "{text}");
    assert!(!text.contains("vendored_works"), "{text}");
}

#[test]
fn a_filter_narrows_the_tests_beside_the_code() {
    let project = project();
    let (ok, text) = jacket(&project, &["test", "--interp", "--no-doc", "triple_works"]);

    assert!(ok, "{text}");
    assert!(text.contains("1 passed"), "{text}");
    assert!(text.contains("triple_works"), "{text}");
}

#[test]
fn check_only_and_listing_see_the_tests_beside_the_code() {
    let project = project();
    let (ok, text) = jacket(&project, &["test", "--check-only", "--no-doc"]);

    assert!(ok, "{text}");
    assert!(text.contains("4 passed"), "{text}");

    let (ok, text) = jacket(&project, &["test", "--list"]);

    assert!(ok, "{text}");

    for name in [
        "double_works: test",
        "triple_works: test",
        "top_works: test",
    ] {
        assert!(text.contains(name), "{name}: {text}");
    }
}

#[test]
fn a_benchmark_beside_the_code_in_a_module_runs() {
    let project = project();
    let (ok, text) = jacket(&project, &["bench", "--no-doc"]);

    assert!(ok, "{text}");
    assert!(text.contains("+ 1 benchmark"), "{text}");
}

#[test]
fn a_build_does_not_contain_the_tests() {
    let project = project();
    let (ok, text) = jacket(&project, &["build"]);

    assert!(ok, "{text}");
    let (ok, text) = jacket(&project, &["run"]);

    assert!(ok, "{text}");
    assert!(text.trim_end().ends_with('4'), "{text}");
    assert!(!text.contains("triple_works"), "{text}");
}

#[test]
fn the_testing_constant_is_true_in_tests_and_false_in_a_build() {
    // The project's `#if TESTING` code names a procedure that does not exist: a build that
    // compiled it would fail, and the tests that use `TESTING` would not compile without it.
    let project = project();
    let (ok, text) = jacket(&project, &["test", "--interp", "--no-doc", "testing_is_on"]);

    assert!(ok, "{text}");
    assert!(text.contains("1 passed"), "{text}");

    let (ok, text) = jacket(&project, &["run"]);

    assert!(ok, "{text}");
}

#[test]
fn a_path_that_does_not_exist_is_an_error_beside_one_that_does() {
    let project = project();
    let out = Command::new(env!("CARGO_BIN_EXE_jacket"))
        .args(["test", "--path", "util", "--path", "utli"])
        .current_dir(&project)
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&out.stderr);

    assert_eq!(out.status.code(), Some(2), "{errors}");
    assert!(errors.contains("utli does not exist"), "{errors}");
}

#[test]
fn two_libraries_with_one_folder_name_both_run_their_tests() {
    let _ = toolchain::paired_jaic(Path::new(env!("CARGO_BIN_EXE_jacket")));
    let project = TempDir::new("jacket-same-folder-name");

    project.write("jacket.toml", "");

    for (folder, name) in [("a/util", "one_works"), ("b/util", "two_works")] {
        project.write(&format!("{folder}/module.jai"), "#load \"t.jai\";\n");
        project.write(
            &format!("{folder}/t.jai"),
            format!("{name} :: () {{ }} @test\n"),
        );
    }

    let (ok, text) = jacket(&project, &["test", "--interp", "--no-doc"]);

    assert!(ok, "{text}");
    assert_eq!(runs_of(&text, "one_works"), 1, "{text}");
    assert_eq!(runs_of(&text, "two_works"), 1, "{text}");
}
