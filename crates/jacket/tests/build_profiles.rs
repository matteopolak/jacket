//! `--profile`, `--release` and `--print-profile`, with a compiler that only records its
//! arguments.
#![cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Output};

use test_support::TempDir;

const COMPILER: &str =
    "#!/bin/sh\nfor a in \"$@\"; do printf '%s\\n' \"$a\"; done > \"$PROFILE_LOG\"\n";

const PROJECT: &str = "[profile.release]\ndebug-info = false\n\
                       [profile.lto]\ninherits = \"release\"\nopt-level = 3\nbackend = \"llvm\"\n\
                       [test.profile.ci]\nretries = 2\n";

fn project() -> (TempDir, std::path::PathBuf) {
    let root = TempDir::new("build-profiles");

    std::fs::write(root.join("jacket.toml"), PROJECT).unwrap();
    let compiler = root.join("jaic");

    std::fs::write(&compiler, COMPILER).unwrap();
    std::fs::set_permissions(&compiler, std::fs::Permissions::from_mode(0o755)).unwrap();
    let jacket = root.join("jacket");

    std::fs::copy(env!("CARGO_BIN_EXE_jacket"), &jacket).unwrap();
    (root, jacket)
}

fn jacket(root: &TempDir, bin: &std::path::Path, args: &[&str]) -> (Output, Vec<String>) {
    let log = root.join("args.txt");
    let _ = std::fs::remove_file(&log);
    let output = Command::new(bin)
        .current_dir(root)
        .args(args)
        .env("PROFILE_LOG", &log)
        .output()
        .unwrap();
    let seen = crate::compiler_args::without_build_defaults(
        std::fs::read_to_string(&log)
            .unwrap_or_default()
            .lines()
            .map(String::from),
    );

    (output, seen)
}

/// The `-build_settings` value jaic is given for these settings.
fn data(fields: &str) -> String {
    jacket_config::profile::Data::parse(&format!("{{ {fields} }}"))
        .unwrap()
        .to_flag()
}

#[test]
fn the_profile_reaches_the_compiler_as_data_and_jacket_flags_do_not() {
    let (root, bin) = project();
    let (output, seen) = jacket(&root, &bin, &["build", "m.jai"]);

    assert!(output.status.success(), "{output:?}");
    assert_eq!(seen, ["m.jai"]);
    let (_, seen) = jacket(&root, &bin, &["build", "--release", "m.jai"]);
    let release =
        data(r#"profile = "release", opt-level = 2, runtime-checks = false, debug-info = false"#);

    assert_eq!(seen, ["-build_settings", &release, "m.jai"]);
    // The command line's own flags follow, and are in the settings already.
    let (_, seen) = jacket(&root, &bin, &["check", "m.jai", "--profile=lto", "-O1"]);

    assert_eq!(
        seen,
        [
            "-check",
            "-build_settings",
            &data(
                r#"profile = "lto", opt-level = 1, runtime-checks = false, debug-info = false, backend = "llvm""#
            ),
            "m.jai",
            "-O1"
        ]
    );
    // After `--` everything is the program's.
    let (_, seen) = jacket(
        &root,
        &bin,
        &[
            "run",
            "--release",
            "m.jai",
            "-interp",
            "--",
            "--profile",
            "x",
        ],
    );

    assert_eq!(
        seen,
        [
            "-build_settings",
            &release,
            "m.jai",
            "-interp",
            "--",
            "--profile",
            "x"
        ]
    );
}

#[test]
fn a_project_build_names_its_output_folder_in_the_profile() {
    let (root, bin) = project();
    let log = root.join("args.txt");
    let (output, _) = jacket(&root, &bin, &["build", "--release", "m.jai"]);

    assert!(output.status.success(), "{output:?}");
    let raw = std::fs::read_to_string(log).unwrap();
    let lines: Vec<&str> = raw.lines().collect();
    let value = |flag: &str| lines[lines.iter().position(|l| *l == flag).unwrap() + 1];
    let profile = jacket_config::profile::Data::parse(value("-build_settings")).unwrap();

    assert_eq!(profile.output_path.as_deref(), Some(value("-output_path")));
    assert_eq!(
        profile.intermediate_path.as_deref(),
        Some(value("-intermediate_path"))
    );
    assert!(value("-output_path").ends_with("/target/out/host/release"));
}

#[test]
fn print_profile_prints_the_settings_and_builds_nothing() {
    let (root, bin) = project();
    let (output, seen) = jacket(
        &root,
        &bin,
        &["build", "--profile", "lto", "--print-profile"],
    );

    assert!(output.status.success(), "{output:?}");
    assert!(seen.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "[profile.lto]\n\
         opt-level = 3           # [profile.lto]\n\
         runtime-checks = false  # built-in release\n\
         debug-info = false      # [profile.release]\n\
         strip = false           # built-in release\n\
         backend = \"llvm\"        # [profile.lto]\n\
         jaic-flags = []         # built-in release\n\
         # jaic flags: -build_settings 'profile = \"lto\", opt-level = 3, runtime-checks = false, debug-info = false, backend = \"llvm\", jaic-flags = []'\n"
    );
    let (output, _) = jacket(&root, &bin, &["test", "--profile", "ci", "--print-profile"]);
    let text = String::from_utf8_lossy(&output.stdout);

    assert!(output.status.success(), "{output:?}");
    assert!(text.starts_with("[profile.ci]\n"), "{text}");
    assert!(
        text.ends_with("# jaic flags: -build_settings 'profile = \"ci\", opt-level = 0, runtime-checks = true, debug-info = true, backend = \"auto\", jaic-flags = []'\n"),
        "{text}"
    );
    let (output, _) = jacket(&root, &bin, &["bench", "--print-profile"]);
    let text = String::from_utf8_lossy(&output.stdout);

    assert!(text.starts_with("[profile.bench]\n"), "{text}");
    assert!(
        text.ends_with("# jaic flags: -build_settings 'profile = \"bench\", opt-level = 2, runtime-checks = false, debug-info = false, backend = \"auto\", jaic-flags = []'\n"),
        "{text}"
    );
}

#[test]
fn an_unknown_profile_is_an_error_naming_the_nearest() {
    let (root, bin) = project();
    let (output, seen) = jacket(&root, &bin, &["build", "--profile", "lot", "m.jai"]);

    assert_eq!(output.status.code(), Some(2));
    assert!(seen.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "error: no profile `lot`\nhelp: did you mean `lto`?\n"
    );
    let (output, _) = jacket(&root, &bin, &["test", "--profile", "cj", "--print-profile"]);

    assert!(
        String::from_utf8_lossy(&output.stderr).contains("did you mean `ci`?"),
        "{output:?}"
    );
}

/// Every profile's flags, and a level given beside them, make a command line jaic accepts.
#[test]
fn the_real_compiler_builds_with_every_profile() {
    let bin = std::path::PathBuf::from(env!("CARGO_BIN_EXE_jacket"));
    let _ = test_support::toolchain::paired_jaic(&bin);
    let root = TempDir::new("build-profiles-real");

    std::fs::write(root.join("jacket.toml"), PROJECT).unwrap();
    std::fs::write(
        root.join("main.jai"),
        "#import \"Basic\";\nmain :: () { print(\"hi\\n\"); }\n",
    )
    .unwrap();

    for args in [
        &["build", "-quiet"][..],
        &["build", "-quiet", "--release"],
        &["build", "-quiet", "--profile", "lto", "-O1"],
        &["build", "-quiet", "--profile", "bench", "-od"],
    ] {
        let output = Command::new(&bin)
            .current_dir(&root)
            .args(args)
            .output()
            .unwrap();

        assert!(output.status.success(), "{args:?}: {output:?}");
    }
}

#[test]
fn debug_meta_reaches_the_compiler_as_its_compile_time_debug_flag() {
    let (root, bin) = project();

    for (given, expected) in [
        ("--debug-meta", "-debug_compile_time"),
        ("--debug-meta=stdio", "-debug_compile_time=stdio"),
        ("--debug-meta=5678", "-debug_compile_time=5678"),
    ] {
        let (output, seen) = jacket(&root, &bin, &["build", given, "m.jai"]);

        assert!(output.status.success(), "{output:?}");
        assert!(seen.contains(&expected.to_string()), "{given}: {seen:?}");
        assert!(!seen.iter().any(|a| a.contains("debug-meta")), "{seen:?}");
    }

    // Arguments for the program, after `--`, are the program's and never reach the compiler.
    let (_, seen) = jacket(&root, &bin, &["run", "m.jai", "--", "--debug-meta"]);

    assert!(!seen.iter().any(|a| a.contains("debug")), "{seen:?}");
}
