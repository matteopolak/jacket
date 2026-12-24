//! The warning `jaic -check` prints for a workspace that asks for output it does not write.

use test_support::TempDir;

/// `jaic -check` only checks workspaces: one asking for an executable compiles, writes nothing
/// and gets a warning that points to `jaic`. `jaic -interp -no_workspace_output` skips the
/// output quietly. (`jaic` and plain `jaic -interp` write it:
/// `run_writes_workspace_output` in native.rs.)
#[test]
fn check_writes_no_workspace_output() {
    let dir = TempDir::new("cli-workspace-no-output");
    let source = dir.join("meta.jai");

    std::fs::write(&source, WORKSPACE_ASKING_FOR_OUTPUT).unwrap();

    for args in [&["-check"][..], &["-interp", "-no_workspace_output"][..]] {
        let output = test_support::jaic!()
            .arg(args[0])
            .arg(&source)
            .args(&args[1..])
            .current_dir(&dir)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);

        assert!(output.status.success(), "{args:?}: {stderr}");
        let written: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .filter(|name| name.to_string_lossy().starts_with("target-prog"))
            .collect();

        assert!(written.is_empty(), "{args:?} wrote {written:?}");
        // `-check` says so, naming the command that would write it; the flag asked for silence.
        let warned = stderr.contains("target-prog") && stderr.contains("to write it");

        assert_eq!(warned, args[0] == "-check", "{args:?}: {stderr}");

        if args[0] == "-check" {
            assert!(
                stderr.contains(&format!(
                    "warning[unwritten-output]: `jaic -check` does not write target-prog (workspace `target` asks for an executable)\n\
                     help: run `jaic {main}` to write it\n",
                    main = source.file_name().unwrap().to_string_lossy()
                )),
                "{stderr}"
            );
        }
    }
}

/// A metaprogram whose workspace asks for an executable `target-prog` in the current directory.
const WORKSPACE_ASKING_FOR_OUTPUT: &str = r##"#import "Basic";
#import "Compiler";
#run {
    set_build_options_dc(.{do_output = false});
    w := compiler_create_workspace("target");
    options := get_build_options(w);
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "target-prog";
    options.output_path = ".";
    set_build_options(options, w);
    add_build_string("#import \"Basic\";\nmain :: () { print(\"built\\n\"); }\n", w);
}
"##;

/// The output path in the `-check` warning is shown relative to where jaic was started, and the
/// help names the main file as it was typed.
#[test]
fn unwritten_workspace_output_names_the_path_and_the_command() {
    let dir = TempDir::new("cli-workspace-direct-run");

    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::create_dir_all(dir.join("libs/Greeting")).unwrap();
    std::fs::write(
        dir.join("libs/Greeting/module.jai"),
        "greeting :: () -> string { return \"hi\"; }\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.jai"),
        "#import \"Basic\";\n#import \"Greeting\";\nmain :: () { print(\"%\\n\", greeting()); }\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("first.jai"),
        r#"#import "Basic";
#import "Compiler";
#run {
    set_build_options_dc(.{do_output = false});
    w := compiler_create_workspace("Build");
    options := get_build_options(w);
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "game";
    options.output_path = "build";
    paths: [..] string;
    for options.import_path array_add(*paths, it);
    array_add(*paths, "libs");
    options.import_path = paths;
    set_build_options(options, w);
    add_build_file("src/main.jai", w);
}
"#,
    )
    .unwrap();
    let output = test_support::jaic!()
        .args(["-check", "first.jai"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{stderr}");
    assert!(
        stderr.contains(
            "warning[unwritten-output]: `jaic -check` does not write build/game (workspace `Build` asks for an executable)\n\
             help: run `jaic first.jai` to write it\n"
        ),
        "{stderr}"
    );
}

/// The unwritten-output warning is styled like every other warning: coloured when colour is
/// asked for, plain under `NO_COLOR`, and it shows the main file relative to the current
/// directory even when it was given as an absolute path.
#[test]
fn unwritten_workspace_output_warning_is_styled_and_relative() {
    let dir = TempDir::new("cli-workspace-warning-style");
    let source = dir.join("meta.jai");

    std::fs::write(&source, WORKSPACE_ASKING_FOR_OUTPUT).unwrap();
    let run = |args: &[&str], no_color: bool| {
        let mut command = test_support::jaic!();

        command
            .arg("-check")
            .arg(&source)
            .args(args)
            .current_dir(&dir);

        if no_color {
            command.env("NO_COLOR", "1");
        } else {
            command.env_remove("NO_COLOR");
        }

        String::from_utf8_lossy(&command.output().unwrap().stderr).into_owned()
    };
    let colored = run(&["--color", "always"], false);

    assert!(colored.contains("\x1b["), "{colored:?}");
    assert!(
        colored.contains("run `jaic meta.jai` to write it"),
        "{colored:?}"
    );

    let plain = run(&[], true);

    assert!(!plain.contains('\x1b'), "{plain:?}");
    assert!(
        plain.contains("help: run `jaic meta.jai` to write it\n"),
        "{plain:?}"
    );
}

/// A code generation that fails leaves no object file behind, empty or partial.
#[test]
fn a_failed_code_generation_leaves_no_object_file() {
    let dir = TempDir::new("cli-failed-codegen-objects");

    std::fs::write(dir.join("main.jai"), "main :: () {}\n").unwrap();

    // The `direct` backend refuses sanitized builds once the output is prepared.
    let output = test_support::jaic!()
        .args(["main.jai", "-backend", "direct", "-sanitize", "address"])
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(!output.status.success());
    let left: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .filter(|name| name != "main.jai")
        .collect();

    assert!(left.is_empty(), "{left:?}");
}

/// An IR file that cannot be written is named in the error.
#[cfg(feature = "llvm")]
#[test]
fn an_ir_file_that_cannot_be_written_is_named() {
    let dir = TempDir::new("cli-unwritable-ir");

    std::fs::write(dir.join("main.jai"), "main :: () {}\n").unwrap();
    let output = test_support::jaic!()
        .args([
            "main.jai",
            "-backend",
            "llvm",
            "-emit_ir",
            "missing/main.ll",
        ])
        .current_dir(&dir)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(!output.status.success(), "{stderr}");
    assert!(stderr.contains("main.ll`"), "{stderr}");
}

/// The objects of a link are the build's own, so a `<name>.o` the user keeps beside the output,
/// such as a C object the program links, stays.
#[test]
fn a_link_leaves_the_object_named_like_its_output() {
    let dir = TempDir::new("cli-object-beside-output");

    std::fs::write(dir.join("main.jai"), "main :: () {}\n").unwrap();
    std::fs::write(dir.join("prog.o"), "mine").unwrap();

    let output = test_support::jaic!()
        .args(["main.jai", "-exe", "prog"])
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(std::fs::read_to_string(dir.join("prog.o")).unwrap(), "mine");

    // Elsewhere the debug information, or objects kept for the debugger, stay beside the program.
    if cfg!(target_os = "linux") {
        let mut left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();

        left.sort();
        assert_eq!(left, ["main.jai", "prog", "prog.o"]);
    }
}
