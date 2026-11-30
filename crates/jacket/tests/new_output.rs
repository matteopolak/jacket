//! `jacket new` prints its status lines on standard error, plain when there is no terminal,
//! and leaves standard output empty.
use std::path::Path;
use std::process::{Command, Output};

use test_support::TempDir;

fn jacket(dir: &Path, args: &[&str], force_color: bool) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_jacket"));

    command
        .args(args)
        .current_dir(dir)
        .env_remove("NO_COLOR")
        .env_remove("FORCE_COLOR")
        .env_remove("CLICOLOR_FORCE");

    if force_color {
        command.env("FORCE_COLOR", "1");
    }

    command.output().expect("start jacket")
}

#[test]
fn new_prints_plain_status_lines_without_a_terminal() {
    let root = TempDir::new("jacket-new-output");
    let made = jacket(&root, &["new", "hello"], false);

    assert!(made.status.success(), "{made:?}");
    assert!(made.stdout.is_empty(), "{made:?}");
    assert_eq!(
        String::from_utf8_lossy(&made.stderr),
        "    Creating program `hello`\n     Created jacket.toml, build.jai, main.jai\n        Next cd hello && jacket run\n"
    );
}

#[test]
fn new_library_points_at_check_and_force_color_paints_the_verbs() {
    let root = TempDir::new("jacket-new-output-lib");
    let made = jacket(&root, &["new", "slugs", "--lib"], true);

    assert!(made.status.success(), "{made:?}");
    assert_eq!(
        String::from_utf8_lossy(&made.stderr),
        "\x1b[1;32m    Creating\x1b[0m library `slugs`\n\x1b[1;32m     Created\x1b[0m jacket.toml, module.jai\n\x1b[1;36m        Next\x1b[0m \x1b[1;36mcd slugs && jacket check\x1b[0m\n"
    );
}

#[test]
fn errors_keep_their_text_and_colour_only_the_label() {
    let root = TempDir::new("jacket-new-output-error");

    std::fs::create_dir(root.join("taken")).unwrap();

    let plain = jacket(&root, &["new", "taken"], false);
    let painted = jacket(&root, &["new", "taken"], true);

    assert_eq!(
        String::from_utf8_lossy(&plain.stderr),
        "error: `taken` already exists\n"
    );
    assert_eq!(
        String::from_utf8_lossy(&painted.stderr),
        "\x1b[1;31merror:\x1b[0m `taken` already exists\n"
    );
}
