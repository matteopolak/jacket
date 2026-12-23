//! A system framework lives only in dyld's cache, so `dlopen("X.framework/X")` finds it through
//! an rpath of the program that calls it. Programs built here and compile-time code have one.
#![cfg(target_os = "macos")]

use std::path::Path;
use std::process::Command;

use test_support::TempDir;

const PROBE: &str = r#"#import "Basic";
#import "POSIX";

probe :: () {
    for string.["CoreFoundation.framework/CoreFoundation", "AudioToolbox.framework/AudioToolbox"] {
        handle := dlopen(temp_c_string(it), RTLD_NOW);
        print("% %\n", it, ifx handle then "opened" else "missing");
    }
}

main :: () { probe(); }
"#;

const OPENED: &str =
    "CoreFoundation.framework/CoreFoundation opened\nAudioToolbox.framework/AudioToolbox opened\n";

const FRAMEWORKS: &str = "/System/Library/Frameworks";

fn project(name: &str) -> TempDir {
    let dir = TempDir::new(name);

    std::fs::write(dir.path().join("probe.jai"), PROBE).unwrap();
    dir
}

/// Runs `command` in `dir` and gives its standard output.
fn run(mut command: Command, dir: &Path) -> String {
    let out = command.current_dir(dir).output().unwrap();

    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn build(dir: &Path, name: &str, args: &[&str]) {
    let mut jaic = test_support::jaic!();

    jaic.arg("probe.jai").args(["-exe", name]).args(args);
    run(jaic, dir);
}

/// The rpaths `file` records, in the order dyld searches them.
fn rpaths(dir: &Path, file: &str) -> Vec<String> {
    let mut otool = Command::new("otool");

    otool.args(["-l", file]);

    let text = run(otool, dir);
    let mut lines = text.lines().map(str::trim);
    let mut found = Vec::new();

    while let Some(line) = lines.next() {
        if line == "cmd LC_RPATH" {
            let path = lines.find_map(|line| line.strip_prefix("path ")).unwrap();

            found.push(path.split(" (offset").next().unwrap().to_string());
        }
    }

    found
}

#[test]
fn a_built_program_opens_a_framework_by_its_relative_path() {
    for backend in ["cranelift", "llvm", "direct"] {
        let dir = project("framework-dlopen-built");

        build(dir.path(), "probe", &["-backend", backend]);
        assert_eq!(
            run(Command::new(dir.path().join("probe")), dir.path()),
            OPENED,
            "{backend}"
        );
    }
}

#[test]
fn compile_time_and_interpreted_code_open_a_framework_by_its_relative_path() {
    let dir = project("framework-dlopen-interpreted");
    let mut interp = test_support::jaic!();

    interp.args(["probe.jai", "-interp"]);
    assert_eq!(run(interp, dir.path()), OPENED);

    std::fs::write(
        dir.path().join("at_run.jai"),
        "#load \"probe.jai\";\n#run,host probe();\n",
    )
    .unwrap();

    let mut checked = test_support::jaic!();

    checked.args(["at_run.jai", "-check", "-quiet"]);
    assert_eq!(run(checked, dir.path()), OPENED);
}

#[test]
fn a_programs_own_rpaths_come_first_and_the_system_folder_is_recorded_once() {
    let dir = project("framework-dlopen-order");

    build(dir.path(), "own", &["-link_arg", "-rpath=/opt/own"]);
    assert_eq!(rpaths(dir.path(), "own"), ["/opt/own", FRAMEWORKS]);

    let named = format!("-rpath={FRAMEWORKS}");

    build(dir.path(), "named", &["-link_arg", &named]);
    assert_eq!(rpaths(dir.path(), "named"), [FRAMEWORKS]);
}

/// A library's rpaths are searched before those of the program that loads it, so it gets none:
/// it would hide a framework the program bundles under a system framework's name.
#[test]
fn a_dynamic_library_records_no_framework_folder() {
    let dir = project("framework-dlopen-library");

    build(dir.path(), "libprobe.dylib", &["-shared"]);
    assert!(rpaths(dir.path(), "libprobe.dylib").is_empty());
}
