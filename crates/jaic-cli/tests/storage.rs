//! `Extensions/Storage` on a file system: programs run with their settings folder in a temporary
//! directory, natively, interpreted and under WASI. The browser's `IndexedDB` host is checked by
//! `tools/browser/check_storage_browser.ts`.
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use test_support::{TempDir, toolchain};

/// Saves and loads under two program names and prints what happens. With the argument `second`
/// it only replaces `slot`.
const PROGRAM: &str = r#"#import "Basic";
First :: #import "Extensions/Storage"(NAME = "first-program");
Second :: #import "Extensions/Storage"(NAME = "second-program");

show :: (names: [] string) {
    for names print(" %", it);
    print("\n");
}

main :: () {
    args := get_command_line_arguments();

    if args.count > 1 {
        print("replace %\n", First.save("saves/slot", cast([] u8) "two"));
        return;
    }

    _, missing := First.load("saves/slot");
    print("load %\n", missing);
    data := "one\0\xff";
    print("save %\n", First.save("saves/slot", cast([] u8) data));
    bytes, error := First.load("saves/slot");
    print("load % % %\n", error, bytes.count, cast(string) bytes == data);
    _, other := Second.load("saves/slot");
    print("second %\n", other);

    for string.["", "/etc/x", "../x", "a/../../x", "a//b", "a/", "C:/x", "a\\b", "a?b", "con", "x.", "saves/slot/./y"] {
        if First.save(it, .[]) != .BAD_NAME print("accepted '%'\n", it);
    }

    print("under a file %\n", First.save("saves/slot/deeper", .[]));
    print("over a folder %\n", First.save("saves", .[]));
    _, folder := First.load("saves");
    print("load a folder %\n", folder);
    print("delete a folder %\n", First.delete("saves"));
    print("save %\n", First.save("a.txt", cast([] u8) "a"));
    print("save %\n", First.save("a/b", cast([] u8) "b"));
    names, listed := First.list();
    print("list % %", listed, names.count);
    show(names);
    First.free_names(names);
    none, empty := Second.list();
    print("second list % %\n", empty, none.count);
}
"#;

/// Deletes everything `PROGRAM` saved.
const CLEAR: &str = r#"#import "Basic";
First :: #import "Extensions/Storage"(NAME = "first-program");

main :: () {
    for string.["saves/slot", "a.txt", "a/b", "a.txt"] print("delete %\n", First.delete(it));
}
"#;

const EXPECTED: &str = "load NOT_FOUND
save NONE
load NONE 5 true
second NOT_FOUND
under a file BAD_NAME
over a folder BAD_NAME
load a folder NOT_FOUND
delete a folder NOT_FOUND
save NONE
save NONE
list NONE 3 a.txt a/b saves/slot
second list NONE 0
";

/// The settings folder the programs get under `home`.
fn settings(home: &Path) -> PathBuf {
    if cfg!(windows) {
        home.to_path_buf()
    } else if cfg!(target_os = "macos") {
        home.join("Library/Application Support")
    } else {
        home.join(".config")
    }
}

fn run(command: &mut Command, home: &Path) -> Output {
    command
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("APPDATA", home)
        .env_remove("XDG_CONFIG_HOME")
        .output()
        .unwrap()
}

fn stdout(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// The program's own run, then a second run that replaces a file another name still links to,
/// which keeps the old content only when the save renames a new file over it.
fn check(dir: &TempDir, start: &dyn Fn(&str) -> Command, home: &Path) {
    assert_eq!(stdout(run(&mut start("program"), home)), EXPECTED);
    let slot = settings(home).join("first-program/saves/slot");
    let kept = dir.join("kept");

    std::fs::hard_link(&slot, &kept).unwrap();
    assert_eq!(
        stdout(run(start("program").arg("second"), home)),
        "replace NONE\n"
    );
    assert_eq!(std::fs::read(&slot).unwrap(), b"two");
    assert_eq!(std::fs::read(&kept).unwrap(), b"one\0\xff");
    assert_eq!(
        std::fs::read_dir(slot.parent().unwrap()).unwrap().count(),
        1,
        "no temporary file is left"
    );
    assert!(!settings(home).join("second-program").exists());

    assert_eq!(
        stdout(run(&mut start("clear"), home)),
        "delete NONE\ndelete NONE\ndelete NONE\ndelete NOT_FOUND\n"
    );
    assert_eq!(
        std::fs::read_dir(slot.parent().unwrap()).unwrap().count(),
        0,
        "deleting leaves the folder, which another program may be saving into"
    );
    std::fs::remove_file(kept).unwrap();
}

fn sources(name: &str) -> TempDir {
    let dir = TempDir::new(name);

    dir.write_all(&[("program.jai", PROGRAM), ("clear.jai", CLEAR)]);
    std::fs::create_dir(dir.join("home")).unwrap();
    dir
}

#[test]
fn storage_saves_in_the_settings_folder_interpreted() {
    let dir = sources("storage-interp");
    let path = dir.path().to_path_buf();
    let start = |name: &str| {
        let mut command = test_support::jaic!();

        command
            .current_dir(&path)
            .args([&format!("{name}.jai"), "-interp", "--"]);
        command
    };

    check(&dir, &start, &dir.join("home"));
}

#[test]
fn storage_saves_in_the_settings_folder_compiled() {
    if !cfg!(feature = "llvm") {
        return;
    }

    let dir = sources("storage-native");

    for name in ["program", "clear"] {
        let output = test_support::jaic!()
            .current_dir(dir.path())
            .args([&format!("{name}.jai"), "-exe", name])
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let path = dir.path().to_path_buf();
    let start =
        |name: &str| Command::new(path.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)));

    check(&dir, &start, &dir.join("home"));
}

/// WASI has no settings folder of its own, so the program saves below `HOME` when it is given.
#[test]
fn storage_saves_to_the_file_system_under_wasi() {
    if cfg!(windows)
        || toolchain::node().is_none()
        || !toolchain::buildable("wasm64-unknown-unknown")
    {
        return;
    }

    let dir = sources("storage-wasi");

    for name in ["program", "clear"] {
        let output = test_support::jaic!()
            .current_dir(dir.path())
            .args([
                &format!("{name}.jai"),
                "-os",
                "wasm",
                "-exe",
                &format!("{name}.wasm"),
            ])
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let path = dir.path().to_path_buf();
    let start = |name: &str| {
        let mut command = toolchain::node().unwrap();

        command
            .arg(test_support::repo::path("tools/wasi_run.ts"))
            .arg(path.join(format!("{name}.wasm")));
        command
    };
    let home = dir.join("home");

    if cfg!(target_os = "macos") {
        // Wasm programs follow the rules of other Unix systems.
        return;
    }

    check(&dir, &start, &home);

    let mut lost = start("program");
    let output = lost
        .env_remove("HOME")
        .env_remove("XDG_CONFIG_HOME")
        .output()
        .unwrap();

    assert!(
        String::from_utf8_lossy(&output.stdout).starts_with("load UNAVAILABLE\nsave UNAVAILABLE\n"),
        "{output:?}"
    );
}

/// The program's name is required, and has to be a folder name.
#[test]
fn storage_needs_a_program_name_that_is_a_folder_name() {
    let dir = TempDir::new("storage-name");

    for (parameters, message) in [
        ("", "Extensions/Storage needs the program's name"),
        ("(NAME = \"a/b\")", "NAME must be a folder name"),
        ("(NAME = \"..\")", "NAME must be a folder name"),
        ("(NAME = \"con\")", "NAME must be a folder name"),
    ] {
        dir.write(
            "program.jai",
            format!("Storage :: #import \"Extensions/Storage\"{parameters};\nmain :: () {{}}\n"),
        );
        let output = test_support::jaic!()
            .current_dir(dir.path())
            .args(["program.jai", "-check"])
            .output()
            .unwrap();
        let shown = String::from_utf8_lossy(&output.stderr);

        assert!(!output.status.success(), "{parameters}");
        assert!(shown.contains(message), "{parameters}: {shown}");
    }
}

/// The module stops at its missing `NAME` in the check of every stdlib module
/// (`stdlib_targets`), so its code is type-checked for each target here, nothing left out.
#[test]
fn storage_type_checks_for_every_target() {
    let dir = TempDir::new("storage-targets");

    dir.write(
        "program.jai",
        "Storage :: #import \"Extensions/Storage\"(NAME = \"checked\");\nmain :: () {}\n",
    );

    for target in [
        "linux-x64",
        "linux-arm64",
        "macos-x64",
        "macos-arm64",
        "windows-x64",
        "windows-arm64",
        "android-x64",
        "android-arm64",
        "ios-arm64",
        "wasm",
    ] {
        let mut command = test_support::jaic!();

        command
            .current_dir(dir.path())
            .args(["program.jai", "-check", "-no_dce"]);

        match target.split_once('-') {
            Some((os, cpu)) => command.args(["-os", os, "-cpu", cpu]),
            None => command.args(["-os", target]),
        };

        let output = command.output().unwrap();

        assert!(
            output.status.success(),
            "{target}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
