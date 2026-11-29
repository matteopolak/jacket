//! `-build_profile`: a plain program gets the profile when its code is generated, a metaprogram
//! never does, `Extensions/Build_Profile` carries it into a workspace the metaprogram builds, and
//! a profile no output received is a warning (`docs/tools/build-profiles.md`).
#![cfg(feature = "llvm")]
use std::path::Path;
use std::process::{Command, Output};

use test_support::TempDir;

const JAIC: &str = env!("CARGO_BIN_EXE_jaic");

const RELEASE: &str = r#"{ name = "release", opt-level = 2, runtime-checks = false, debug-info = true, backend = "auto", jaic-flags = [] }"#;

/// A program whose cast fails its range check: with checks it stops, without them it prints the
/// low byte (44).
const NARROWING: &str = r#"#import "Basic";
big: s64 = 300;
main :: () { small := cast(u8) big; print("%\n", small); }
"#;

fn jaic(dir: &Path, args: &[&str]) -> Output {
    Command::new(JAIC)
        .args(args)
        .current_dir(dir)
        .env("JAIC_PROGRESS", "plain")
        .env_remove("JACKET_PROJECT")
        .env_remove("JAIC_REPORT_EXE")
        .output()
        .unwrap()
}

fn succeeded(output: &Output) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();

    assert!(
        output.status.success(),
        "{:?}: {stderr}",
        output.status.code()
    );
    stderr
}

fn run(exe: &Path) -> Output {
    Command::new(exe).output().unwrap()
}

#[test]
fn a_plain_program_gets_the_profile_when_it_is_written() {
    let dir = TempDir::new("build-profile-plain");

    std::fs::write(dir.join("main.jai"), NARROWING).unwrap();
    let stderr = succeeded(&jaic(&dir, &["main.jai", "-build_profile", RELEASE]));

    assert!(stderr.contains("Finished optimized"), "{stderr}");
    let ran = run(&dir.join("main"));

    assert!(ran.status.success(), "{ran:?}");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "44\n");

    // Without a profile the same program keeps its checks.
    succeeded(&jaic(&dir, &["main.jai"]));
    assert!(!run(&dir.join("main")).status.success());
}

#[test]
fn command_line_flags_win_over_the_profile() {
    let dir = TempDir::new("build-profile-flags-win");

    std::fs::write(dir.join("main.jai"), NARROWING).unwrap();
    let stderr = succeeded(&jaic(
        &dir,
        &["main.jai", "-build_profile", RELEASE, "-very_debug"],
    ));

    assert!(stderr.contains("Finished debug [unoptimized]"), "{stderr}");
    assert!(!run(&dir.join("main")).status.success());
}

#[test]
fn a_metaprogram_is_compiled_without_the_profile() {
    let dir = TempDir::new("build-profile-metaprogram");
    let build = r#"#import "Basic";
#import "Compiler";
big: s64 = 300;
#run {
    set_build_options_dc(.{do_output = false});
    options := get_build_options();
    assert(options.llvm_options.bitcode_optimization_setting == .UNSET);
    assert(options.array_bounds_check == .ON);
    assert(options.stack_trace);
    small := cast(u8) big;   // the metaprogram's own checks stay on: this stops the build
}
"#;

    std::fs::write(dir.join("build.jai"), build).unwrap();
    let output = jaic(&dir, &["build.jai", "-build_profile", RELEASE]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("cast"), "{stderr}");
}

/// A `build.jai` that compiles `main.jai` into `out/`, calling `apply_build_profile` when `apply`
/// says so. `after` runs on the options after that call.
fn builder(dir: &Path, apply: bool, after: &str) -> String {
    let out = dir.join("out");

    std::fs::write(dir.join("main.jai"), NARROWING).unwrap();
    format!(
        r#"#import "Basic";
#import "Compiler";
#import "Extensions/Build_Profile";
#run {{
    set_build_options_dc(.{{do_output = false}});
    w := compiler_create_workspace("program");
    options := get_build_options(w);
    options.output_path = {out:?};
    options.output_executable_name = "main";
    {apply}
    {after}
    set_build_options(options, w);
    add_build_file({main:?}, w);
}}
"#,
        out = out.to_str().unwrap(),
        main = dir.join("main.jai").to_str().unwrap(),
        apply = if apply {
            "apply_build_profile(*options);"
        } else {
            ""
        },
    )
}

#[test]
fn apply_build_profile_carries_the_profile_into_a_created_workspace() {
    let dir = TempDir::new("build-profile-apply");
    let check = r#"assert(options.llvm_options.bitcode_optimization_setting == .O2);
    assert(options.array_bounds_check == .OFF);
    assert(!options.stack_trace);
    profile := build_profile();
    assert(profile.name == "release");
    assert(profile.opt_level == 2);
    assert(!profile.runtime_checks);"#;

    std::fs::write(dir.join("build.jai"), builder(&dir, true, check)).unwrap();
    let stderr = succeeded(&jaic(&dir, &["build.jai", "-build_profile", RELEASE]));

    assert!(!stderr.contains("warning"), "{stderr}");
    let ran = run(&dir.join("out/main"));

    assert_eq!(String::from_utf8_lossy(&ran.stdout), "44\n", "{ran:?}");
}

#[test]
fn fields_the_metaprogram_sets_after_applying_win() {
    let dir = TempDir::new("build-profile-later-wins");
    let after = "options.cast_bounds_check = .FATAL;";

    std::fs::write(dir.join("build.jai"), builder(&dir, true, after)).unwrap();
    succeeded(&jaic(&dir, &["build.jai", "-build_profile", RELEASE]));
    assert!(!run(&dir.join("out/main")).status.success());
}

#[test]
fn the_profile_fills_the_output_folder() {
    let dir = TempDir::new("build-profile-output-path");
    let folder = dir.join("profile-out");
    let profile = format!(
        r#"{{ name = "release", opt-level = 2, runtime-checks = false, output-path = {:?} }}"#,
        folder.to_str().unwrap()
    );

    std::fs::write(dir.join("build.jai"), builder(&dir, true, "")).unwrap();
    succeeded(&jaic(&dir, &["build.jai", "-build_profile", &profile]));
    assert!(folder.join("main").is_file());
}

#[test]
fn build_profile_is_empty_without_a_profile() {
    let dir = TempDir::new("build-profile-none");
    let check = r#"profile := build_profile();
    assert(profile.name == "");
    assert(options.llvm_options.bitcode_optimization_setting == .UNSET);
    assert(options.array_bounds_check == .ON);"#;

    std::fs::write(dir.join("build.jai"), builder(&dir, true, check)).unwrap();
    let stderr = succeeded(&jaic(&dir, &["build.jai"]));

    assert!(!stderr.contains("warning"), "{stderr}");
}

#[test]
fn a_profile_no_output_received_is_a_warning() {
    let dir = TempDir::new("build-profile-unapplied");

    std::fs::write(dir.join("build.jai"), builder(&dir, false, "")).unwrap();
    let stderr = succeeded(&jaic(&dir, &["build.jai", "-build_profile", RELEASE]));

    assert!(
        stderr.contains("warning[unapplied-build-profile]: build profile `release` reached no workspace that wrote output"),
        "{stderr}"
    );
    assert!(
        stderr.contains("`apply_build_profile(*options)`"),
        "{stderr}"
    );
    assert!(stderr.contains("`Extensions/Build_Profile`"), "{stderr}");
    // The program was still written, with its checks on.
    assert!(!run(&dir.join("out/main")).status.success());

    let denied = jaic(
        &dir,
        &[
            "build.jai",
            "-build_profile",
            RELEASE,
            "-D",
            "unapplied-build-profile",
        ],
    );
    let stderr = String::from_utf8_lossy(&denied.stderr);

    assert_eq!(denied.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("error[unapplied-build-profile]"),
        "{stderr}"
    );
}

#[test]
fn a_profile_that_changes_nothing_needs_no_applying() {
    let dir = TempDir::new("build-profile-debug");
    let debug = r#"{ name = "debug" }"#;

    std::fs::write(dir.join("build.jai"), builder(&dir, false, "")).unwrap();
    let stderr = succeeded(&jaic(&dir, &["build.jai", "-build_profile", debug]));

    assert!(!stderr.contains("warning"), "{stderr}");
}

#[test]
fn a_malformed_profile_is_a_command_line_mistake() {
    let dir = TempDir::new("build-profile-malformed");

    std::fs::write(dir.join("main.jai"), NARROWING).unwrap();

    for (profile, expected) in [
        ("release", "`-build_profile` takes a TOML inline table"),
        ("{ opt-level = 2 }", "missing field `name`"),
        (
            r#"{ name = "x", opt-level = 9 }"#,
            "opt-level must be 0, 1, 2 or 3",
        ),
        (
            r#"{ name = "x", inherits = "release" }"#,
            "unknown field `inherits`",
        ),
    ] {
        let output = jaic(&dir, &["main.jai", "-build_profile", profile]);
        let stderr = String::from_utf8_lossy(&output.stderr);

        assert_eq!(output.status.code(), Some(2), "{profile}: {stderr}");
        assert!(stderr.contains(expected), "{profile}: {stderr}");
    }
}
