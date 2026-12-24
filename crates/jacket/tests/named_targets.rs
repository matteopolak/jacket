//! `--target NAME` and `jacket toolchain`, with a compiler that only records its arguments.
// Unix only: the stand-in compiler is a shell script, and Windows starts only an `.exe` by the
// name `jaic`.
#![cfg(unix)]
use std::process::{Command, Output};

use test_support::TempDir;

const COMPILER: &str =
    "#!/bin/sh\nfor a in \"$@\"; do printf '%s\\n' \"$a\"; done > \"$TARGET_LOG\"\n";

const PROJECT: &str = "[target.pico]\ntriple = \"thumbv6m-none-eabi\"\nrunner = \"flash {exe}\"\n\
                       [target.dev]\nboard = \"Qemu_Virt_Aarch64\"\n";

fn project() -> (TempDir, std::path::PathBuf) {
    let root = TempDir::new("named-targets");

    std::fs::write(root.join("jacket.toml"), PROJECT).unwrap();
    let compiler = root.join("jaic");

    test_support::program::write(&compiler, COMPILER);
    let jacket = root.join("jacket");

    test_support::program::copy(env!("CARGO_BIN_EXE_jacket"), &jacket);
    (root, jacket)
}

fn jacket(root: &TempDir, bin: &std::path::Path, args: &[&str]) -> (Output, Vec<String>) {
    let log = root.join("args.txt");
    let _ = std::fs::remove_file(&log);
    let output = Command::new(bin)
        .current_dir(root)
        .args(args)
        .env("TARGET_LOG", &log)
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

#[test]
fn jacket_target_is_the_target_of_commands_that_name_none() {
    let (root, bin) = project();
    let built_for = |args: &[&str]| {
        let log = root.join("args.txt");
        let output = Command::new(&bin)
            .current_dir(&root)
            .args(args)
            .env("TARGET_LOG", &log)
            .env("JACKET_TARGET", "x86_64-pc-windows-gnu")
            .output()
            .unwrap();

        assert!(output.status.success(), "{output:?}");
        std::fs::read_to_string(&log).unwrap()
    };

    assert!(built_for(&["build", "m.jai"]).contains("-target\nx86_64-pc-windows-gnu\n"));
    let named = built_for(&["build", "m.jai", "--target", "pico"]);

    assert!(named.contains("-target\nthumbv6m-none-eabi\n"), "{named}");
    assert!(!named.contains("windows"), "{named}");
}

#[test]
fn a_named_target_reaches_the_compiler_as_its_triple_and_board_plugin() {
    let (root, bin) = project();
    let (output, seen) = jacket(&root, &bin, &["build", "m.jai", "--target", "pico", "-O2"]);

    assert!(output.status.success(), "{output:?}");
    // `-O2` is in the build's settings as well as on the command line.
    let settings = jacket_config::profile::Data::parse(r#"{ profile = "debug", opt-level = 2 }"#)
        .unwrap()
        .to_flag();

    assert_eq!(
        seen,
        [
            "-build_settings",
            &settings,
            "m.jai",
            "-target",
            "thumbv6m-none-eabi",
            "-O2"
        ]
    );

    let (_, seen) = jacket(&root, &bin, &["check", "m.jai", "--target=dev"]);

    assert_eq!(
        seen,
        [
            "-check",
            "m.jai",
            "+Extensions/Embedded/Boards/Qemu_Virt_Aarch64"
        ]
    );
}

#[test]
fn a_triple_still_reaches_the_compiler_untouched() {
    let (root, bin) = project();
    let (_, seen) = jacket(
        &root,
        &bin,
        &["build", "m.jai", "-target", "x86_64-pc-windows-gnu"],
    );

    assert_eq!(seen, ["m.jai", "-target", "x86_64-pc-windows-gnu"]);
}

#[test]
fn an_unknown_target_names_the_nearest_one() {
    let (root, bin) = project();
    let (output, seen) = jacket(&root, &bin, &["build", "m.jai", "--target", "pic"]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(2), "{stderr}");
    assert!(stderr.contains("unknown target `pic`"), "{stderr}");
    assert!(stderr.contains("did you mean `pico`?"), "{stderr}");
    assert!(seen.is_empty(), "the compiler must not start");
}

#[test]
fn the_toolchain_command_lists_tables_and_boards() {
    let (root, bin) = project();
    let (output, _) = jacket(&root, &bin, &["toolchain"]);
    let text = String::from_utf8_lossy(&output.stdout);

    assert!(output.status.success(), "{text}");
    assert!(text.starts_with("TARGET"), "{text}");
    let row = |name: &str| text.lines().find(|l| l.starts_with(name)).unwrap_or("");

    assert!(
        row("pico").contains("thumbv6m-none-eabi") && row("pico").contains("missing"),
        "{text}"
    );
    assert!(
        row("dev").contains("aarch64-none-elf") && row("dev").contains("project"),
        "{text}"
    );
    assert!(row("Qemu_Virt_Aarch64").contains("built in"), "{text}");
}

#[test]
fn run_says_which_app_targets_it_only_builds() {
    let (root, bin) = project();

    for (target, app) in [
        ("android", "Android apps"),
        ("ios", "iOS apps"),
        ("ios-simulator", "iOS apps"),
        ("web", "web pages"),
        ("web64", "web pages"),
    ] {
        let (output, seen) = jacket(&root, &bin, &["run", "m.jai", "--target", target]);
        let errors = String::from_utf8_lossy(&output.stderr);

        assert!(!output.status.success() && seen.is_empty(), "{errors}");
        assert!(
            errors.contains(&format!("`jacket run` doesn't start {app}")),
            "{errors}"
        );
        assert!(
            errors.contains(&format!("jacket build --target {target}")),
            "{errors}"
        );
    }
}
