//! `unportable_run`: a run is read past the calls every machine answers, to the one that not
//! every machine can make.
use std::process::Command;

use test_support::TempDir;

/// A Windows build's run that reads its environment, random bytes and a long path name before
/// it starts a process.
const PROGRAM: &str = r#"#if OS == .WINDOWS {
    kernel32 :: #library,system "kernel32";
    bcrypt :: #library,system "bcrypt";
    GetEnvironmentVariableW :: (name: *u16, buffer: *u16, size: u32) -> u32 #foreign kernel32;
    BCryptGenRandom :: (algorithm: *void, buffer: *u8, size: u32, flags: u32) -> s32 #foreign bcrypt;
    GetLongPathNameW :: (path: *u16, buffer: *u16, size: u32) -> u32 #foreign kernel32;
    CreateProcessW :: (application: *u16, command: *u16, process: *void, thread: *void, inherit: s32, flags: u32, environment: *void, directory: *u16, startup: *void, information: *void) -> s32 #foreign kernel32;

    #run {
        name := u16.[#char "X", 0];
        seed: [4] u8;

        GetEnvironmentVariableW(name.data, null, 0);
        BCryptGenRandom(null, seed.data, 4, 2);
        GetLongPathNameW(name.data, null, 0);
        CreateProcessW(null, null, null, null, 0, 0, null, null, null, null);
    }
}

main :: () {}
"#;

#[test]
fn a_windows_run_is_read_past_its_portable_calls() {
    let root = TempDir::new("unportable-run-windows");

    std::fs::write(
        root.join("jacket.toml"),
        "[lint.rules]\nunportable_run = \"warn\"\n\n[lint.portability]\ntargets = [\"windows\"]\n",
    )
    .unwrap();
    std::fs::write(root.join("a.jai"), PROGRAM).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_jailint"))
        .current_dir(&root)
        .args(["--color", "never", "."])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(
        stdout.contains("this `#run` calls `CreateProcessW`"),
        "{stdout}{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// What `jailint .` prints for a folder of `files` checked for Windows.
fn lint_for_windows(name: &str, files: &[(&str, &str)]) -> String {
    let root = TempDir::new(name);

    std::fs::write(
        root.join("jacket.toml"),
        "[lint.rules]\nunportable_run = \"warn\"\n\n[lint.portability]\ntargets = [\"windows\"]\n",
    )
    .unwrap();

    for (file, text) in files {
        std::fs::write(root.join(file), text).unwrap();
    }

    let output = Command::new(env!("CARGO_BIN_EXE_jailint"))
        .current_dir(&root)
        .args(["--color", "never", "-os", "linux", "."])
        .output()
        .unwrap();

    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// A Windows process started by a `#run`, which only a Windows machine can do.
const SPAWNS: &str = r#"
kernel32 :: #library,system "kernel32";
CreateProcessW :: (application: *u16, command: *u16, process: *void, thread: *void, inherit: s32, flags: u32, environment: *void, directory: *u16, startup: *void, information: *void) -> s32 #foreign kernel32;
spawn :: () { CreateProcessW(null, null, null, null, 0, 0, null, null, null, null); }
"#;

#[test]
fn a_run_after_a_failed_one_is_still_reported() {
    let program = format!(
        "#if OS == .WINDOWS {{{SPAWNS}\n#run {{ x := 0; assert(x == 1); }}\n#run spawn();\n}}\nmain :: () {{}}\n"
    );
    let shown = lint_for_windows("unportable-run-after-failed", &[("a.jai", &program)]);

    assert!(
        shown.contains("this `#run` calls `CreateProcessW`"),
        "{shown}"
    );
}

#[test]
fn a_run_in_a_workspace_of_a_failed_build_is_reported() {
    let build = r#"#import "Compiler";

#run {
    set_build_options_dc(.{ do_output = false });
    w := compiler_create_workspace("child");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    add_build_string("IN_CHILD :: true;", w);
    add_build_file("spawns.jai", w);
}
#run { x := 0; assert(x == 1); }
"#;
    // Only the child declares `IN_CHILD`, so no other compile reaches the `#run`.
    let spawns = format!(
        "#if IN_CHILD {{\n#if OS == .WINDOWS {{{SPAWNS}\n#run spawn();\n}}\n}}\nmain :: () {{}}\n"
    );
    let shown = lint_for_windows(
        "unportable-run-child",
        &[("build.jai", build), ("spawns.jai", &spawns)],
    );

    assert!(
        shown.contains("this `#run` calls `CreateProcessW`"),
        "{shown}"
    );
}

#[test]
fn a_run_is_shown_in_a_file_only_the_other_systems_load() {
    // The compile for the linter's own target never reads `win.jai`: only the pass for Windows
    // has its text to show.
    let program = "#if OS == .WINDOWS {\n#load \"win.jai\";\n}\nmain :: () {}\n";
    let spawns = format!("{SPAWNS}\n#run spawn();\n");
    let shown = lint_for_windows(
        "unportable-run-loaded",
        &[("a.jai", program), ("win.jai", &spawns)],
    );

    assert!(
        shown.contains("this `#run` calls `CreateProcessW`"),
        "{shown}"
    );
}
