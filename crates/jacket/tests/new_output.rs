//! `jacket new` prints its status lines on standard error, plain when there is no terminal,
//! and leaves standard output empty.
use std::path::Path;
use std::process::{Command, Output};

use test_support::{TempDir, toolchain};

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
fn new_prints_a_header_rows_and_a_verdict_without_a_terminal() {
    let root = TempDir::new("jacket-new-output");
    let made = jacket(&root, &["new", "hello"], false);

    assert!(made.status.success(), "{made:?}");
    assert!(made.stdout.is_empty(), "{made:?}");
    assert_eq!(
        String::from_utf8_lossy(&made.stderr),
        "> hello  new program\n  created    jacket.toml\n  created    build.jai\n  created    main.jai\n  created    .git\n  next       cd hello && jacket run\n+ created hello\n"
    );
}

#[test]
fn new_library_points_at_check_and_force_color_paints_the_labels() {
    let root = TempDir::new("jacket-new-output-lib");
    let made = jacket(&root, &["new", "slugs", "--lib"], true);

    assert!(made.status.success(), "{made:?}");
    assert_eq!(
        String::from_utf8_lossy(&made.stderr),
        "\x1b[1m> slugs\x1b[0m  \x1b[2mnew library\x1b[0m\n  \x1b[2mcreated   \x1b[0m jacket.toml\n  \x1b[2mcreated   \x1b[0m module.jai\n  \x1b[2mcreated   \x1b[0m .git\n  \x1b[2mnext      \x1b[0m cd slugs && jacket check\n\x1b[32m+\x1b[0m created \x1b[1mslugs\x1b[0m\n"
    );
}

/// The new project's build program asks for an executable, which `jacket check` is not expected
/// to write.
#[test]
fn a_new_project_checks_without_warnings() {
    let _ = toolchain::paired_jaic(Path::new(env!("CARGO_BIN_EXE_jacket")));
    let root = TempDir::new("jacket-new-output-check");
    let made = jacket(&root, &["new", "hello"], false);

    assert!(made.status.success(), "{made:?}");
    let checked = Command::new(env!("CARGO_BIN_EXE_jacket"))
        .arg("check")
        .current_dir(root.join("hello"))
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .output()
        .expect("start jacket");
    let stderr = String::from_utf8_lossy(&checked.stderr);

    assert!(checked.status.success(), "{stderr}");
    assert!(!stderr.contains("warning"), "{stderr}");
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

/// A library's `module.jai` is checked as a module that is imported, so it may take parameters:
/// they have their defaults, and every declaration is still type-checked.
#[test]
fn a_library_with_module_parameters_checks_and_builds_as_a_module() {
    let _ = toolchain::paired_jaic(Path::new(env!("CARGO_BIN_EXE_jacket")));
    let root = TempDir::new("jacket-new-output-params");
    let made = jacket(&root, &["new", "slugs", "--lib"], false);

    assert!(made.status.success(), "{made:?}");
    let library = root.join("slugs");
    let run = |command: &str, text: &str| {
        std::fs::write(library.join("module.jai"), text).unwrap();
        let out = jacket(&library, &[command], false);

        (
            out.status.success(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    let parameters = "#module_parameters(SHOUT := false);\n";

    let (ok, text) = run(
        "check",
        &format!("{parameters}loud :: () -> bool {{ return SHOUT; }}\n"),
    );

    assert!(ok, "{text}");

    let (ok, text) = run(
        "check",
        &format!("{parameters}unused :: () {{ x: int = SHOUT; }}\n"),
    );

    assert!(!ok && text.contains("type-mismatch"), "{text}");

    let (ok, text) = run(
        "build",
        &format!("{parameters}loud :: () -> bool {{ return SHOUT; }}\n"),
    );

    assert!(!ok && text.contains("has no `main` procedure"), "{text}");
}

#[test]
fn new_in_the_current_directory_points_at_init() {
    let root = TempDir::new("jacket-new-output-dot");
    let made = jacket(&root, &["new", "."], false);
    let errors = String::from_utf8_lossy(&made.stderr);

    assert_eq!(made.status.code(), Some(2), "{made:?}");
    assert!(
        errors.contains("`.` does not name a new directory") && errors.contains("`jacket init`"),
        "{errors}"
    );
}
