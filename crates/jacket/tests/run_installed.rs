//! `jacket run` on a project `jacket new` made, with the tools laid out like a release archive
//! (`jacket` and `jaic` side by side). The project's build metaprogram
//! names its own executable, which `jacket` cannot work out from the command line.
use std::process::Command;

use installed::{archive, jacket, scratch, stdlib};

use crate::installed;

#[test]
fn run_starts_the_program_a_new_project_builds() {
    let root = scratch("new");
    let Some(exe) = archive(&root) else {
        return;
    };
    let made = jacket(&exe, &root, &["new", "demo"]);

    assert!(made.status.success(), "{made:?}");
    let out = jacket(&exe, &root.join("demo"), &["run"]);
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(out.status.success(), "{stderr}");
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("Hello from demo!"),
        "{out:?}"
    );
}

/// The new project's metaprogram gives its program the build profile and the profile's output
/// folder, so `--release` reaches it without a warning.
#[test]
fn a_new_project_builds_its_program_with_the_profile() {
    let root = scratch("new-release");
    let Some(exe) = archive(&root) else {
        return;
    };
    let made = jacket(&exe, &root, &["new", "demo"]);

    assert!(made.status.success(), "{made:?}");
    let out = jacket(&exe, &root.join("demo"), &["run", "--release"]);
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(out.status.success(), "{stderr}");
    assert!(!stderr.contains("unapplied-build-profile"), "{stderr}");
    assert!(
        root.join("demo/target/out/host/release/demo").is_file()
            || root.join("demo/target/out/host/release/demo.exe").is_file(),
        "{stderr}"
    );
}

#[test]
fn run_starts_a_program_built_from_one_file() {
    let root = scratch("file");
    let Some(exe) = archive(&root) else {
        return;
    };

    std::fs::write(
        root.join("hi.jai"),
        "#import \"Basic\";\nmain :: () { print(\"plain file\\n\"); }\n",
    )
    .expect("write the source");
    let out = jacket(&exe, &root, &["run", "hi.jai", "-exe", "named"]);

    assert!(out.status.success(), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stdout).contains("plain file"));
}

/// `jacket run` names the project in jaic's status lines and adds its own `Running` line.
#[test]
fn run_shows_the_build_status() {
    let root = scratch("status");
    let Some(exe) = archive(&root) else {
        return;
    };
    let made = jacket(&exe, &root, &["new", "demo"]);

    assert!(made.status.success(), "{made:?}");
    let out = Command::new(&exe)
        .arg("run")
        .current_dir(root.join("demo"))
        .env("JAIC_STDLIB", stdlib())
        .env("JAIC_PROGRESS", "plain")
        .output()
        .expect("start jacket");
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(out.status.success(), "{stderr}");
    let lines: Vec<&str> = stderr.lines().collect();

    assert!(
        lines[0].starts_with("   Toolchain jaic ") && lines[0].contains(", debug profile, "),
        "{stderr}"
    );
    assert!(lines[1].starts_with("   Compiling demo ("), "{stderr}");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("    Finished debug [unoptimized] in ")),
        "{stderr}"
    );
    assert!(
        lines
            .last()
            .is_some_and(|l| l.starts_with("     Running `")),
        "{stderr}"
    );
    assert!(!stderr.contains('\x1b'), "{stderr}");
}

/// Each kind of status line has its own colour: the toolchain in cyan, the work in green, and
/// the hand-off to the program in magenta. `--quiet` hides them all.
#[test]
fn run_paints_each_kind_of_status_line() {
    let root = scratch("colours");
    let Some(exe) = archive(&root) else {
        return;
    };
    let made = jacket(&exe, &root, &["new", "demo"]);

    assert!(made.status.success(), "{made:?}");
    let run = |args: &[&str]| {
        Command::new(&exe)
            .args(args)
            .current_dir(root.join("demo"))
            .env("JAIC_STDLIB", stdlib())
            .env("JAIC_PROGRESS", "plain")
            .env("FORCE_COLOR", "1")
            .output()
            .expect("start jacket")
    };
    let out = run(&["run"]);
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(out.status.success(), "{stderr}");
    assert!(
        stderr.starts_with("\x1b[1;36m   Toolchain\x1b[0m jaic "),
        "{stderr}"
    );
    assert!(
        stderr.contains("\x1b[1;32m   Compiling\x1b[0m demo ("),
        "{stderr}"
    );
    assert!(
        stderr.contains("\x1b[1;32m    Finished\x1b[0m "),
        "{stderr}"
    );
    assert!(
        stderr.contains("\x1b[1;35m     Running\x1b[0m `"),
        "{stderr}"
    );

    let quiet = run(&["run", "--quiet"]);
    let stderr = String::from_utf8_lossy(&quiet.stderr);

    assert!(quiet.status.success(), "{stderr}");
    assert!(!stderr.contains("Toolchain"), "{stderr}");
    assert!(!stderr.contains("Running"), "{stderr}");
}

/// `jacket build` prints the toolchain line too, naming LLVM for a release build.
#[test]
fn build_names_the_toolchain_before_compiling() {
    let root = scratch("build-toolchain");
    let Some(exe) = archive(&root) else {
        return;
    };
    let made = jacket(&exe, &root, &["new", "demo"]);

    assert!(made.status.success(), "{made:?}");
    let out = Command::new(&exe)
        .args(["build", "--release"])
        .current_dir(root.join("demo"))
        .env("JAIC_STDLIB", stdlib())
        .env("JAIC_PROGRESS", "plain")
        .output()
        .expect("start jacket");
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(out.status.success(), "{stderr}");
    assert!(
        stderr.lines().next().is_some_and(
            |l| l.starts_with("   Toolchain jaic ") && l.contains(", release profile, ")
        ),
        "{stderr}"
    );
    assert!(
        stderr.lines().any(|l| l.starts_with("     Backend llvm ")),
        "{stderr}"
    );
}
