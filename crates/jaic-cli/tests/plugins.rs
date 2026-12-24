//! `+Plugin` arguments drive the Compiler hooks of a child workspace.
use std::process::Command;

use test_support::TempDir;

const PLUGIN: &str = include_str!("../../../tests/compiler/semantics/plugin-lifecycle.jai");

#[test]
fn plugin_hooks_build_and_execute_a_real_native_child_workspace() {
    let dir = TempDir::new("cli-plugins");

    std::fs::create_dir_all(dir.join("modules/Lifecycle")).unwrap();
    std::fs::write(dir.join("modules/Lifecycle/module.jai"), PLUGIN).unwrap();
    let source = dir.join("program.jai");

    std::fs::write(
        &source,
        "#import \"Basic\"; main :: () { assert(generated==42); }\n",
    )
    .unwrap();
    let exe = dir.join("program");

    for check in [true, false] {
        let mut command = test_support::jaic!();

        command.arg(&source);

        if check {
            command.arg("-check");
        } else {
            command.arg("-exe").arg(&exe);
        }

        let output = command.args(["+Lifecycle", "accept"]).output().unwrap();

        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );

        if !check {
            assert!(Command::new(&exe).status().unwrap().success());
        }
    }

    let output = test_support::jaic!()
        .arg(&source)
        .args(["-check", "+Lifecycle", "refuse"])
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("plugin initialization failed"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn runtime_storage_options_distinguish_metadata_from_target_initialization() {
    let dir = TempDir::new("cli-runtime-settings");
    let source = dir.join("settings.jai");

    for no_output in [false, true] {
        let output_setting = if no_output {
            "options.output_type=.NO_OUTPUT;"
        } else {
            ""
        };
        let text = format!(
            r#"
            C :: #import "Compiler";
            #run {{
                options:=C.get_build_options();
                options.temporary_storage_size=65536;
                {output_setting}
                C.set_build_options(options);
                got:=C.get_build_options();
                if got.temporary_storage_size!=65536 C.compiler_report("",0,0,"option was lost");
            }}
            main :: () {{}}
        "#
        );

        std::fs::write(&source, text).unwrap();
        let output = test_support::jaic!()
            .arg(&source)
            .arg("-check")
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.stdout.is_empty() && output.stderr.is_empty());
        // Both metadata-only and initialized production runtimes support this
        // setting. Real allocation, zero storage and late updates are checked
        // by runtime_config; the core suite still rejects old consumers.
    }
}

#[test]
fn module_scope_factories_support_default_and_explicit_parameters() {
    let dir = TempDir::new("cli-scoped-plugins");

    std::fs::create_dir_all(dir.join("modules/Scoped")).unwrap();
    let plugin=format!("#module_parameters (XYZ := true);\n#scope_module;\n{}\n#scope_export;\n",PLUGIN.replace("C.add_build_string(\"generated :: 42;\", p.workspace);","if XYZ C.add_build_string(\"generated :: 42;\", p.workspace); else C.add_build_string(\"generated :: 43;\", p.workspace);"));

    std::fs::write(dir.join("modules/Scoped/module.jai"), plugin).unwrap();
    let source = dir.join("program.jai");

    for (import, expected) in [("+Scoped", 42), ("+Scoped(XYZ=false)", 43)] {
        std::fs::write(
            &source,
            format!("#import \"Basic\"; main :: () {{ assert(generated=={expected}); }}"),
        )
        .unwrap();
        let output = test_support::jaic!()
            .arg(&source)
            .args(["-check", import, "accept"])
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn autorun_runs_the_built_program_with_the_options_after_it() {
    let dir = TempDir::new("cli-plugins-autorun");
    let source = dir.join("program.jai");

    std::fs::write(
        &source,
        "#import \"Basic\";\nmain :: () { args := get_command_line_arguments(); print(\"ran with %\\n\", args[1]); }\n",
    )
    .unwrap();
    let output = test_support::jaic!()
        .current_dir(&dir)
        .arg(&source)
        .args(["+Autorun", "first"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{stderr}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "ran with first\n",
        "{stderr}"
    );
}

#[test]
fn test_discovery_names_the_example_of_a_bad_bench_note() {
    let dir = TempDir::new("cli-plugins-bench-note");
    let source = dir.join("bench.jai");

    std::fs::write(
        &source,
        "#import \"Extensions/Testing\";\nslow :: (b: *Bench) {} @bench @samples(lots)\n",
    )
    .unwrap();
    let output = test_support::jaic!()
        .arg(&source)
        .args(["-check", "+Extensions/Testing/Discovery"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(!output.status.success(), "{stderr}");
    assert!(
        stderr
            .contains("@samples takes a positive whole number, as in `@samples(100)`, not `lots`"),
        "{stderr}"
    );
}

/// Naming a vector operation of `Extensions/SIMD` in a body makes no code run, so every
/// procedure a body calls is still made: a page writer that searches for a byte builds with the
/// plugin that discovers tests.
#[test]
fn test_discovery_builds_a_test_that_searches_text_with_vector_operations() {
    let dir = TempDir::new("cli-plugins-vector-search");
    let source = dir.join("tests.jai");

    std::fs::write(
        &source,
        "#import \"Basic\";\n#import \"Extensions/Web\";\n#import \"Extensions/Testing\";\n\
         trusted_fragment_links_are_checked :: () {\n    out: Out;\n    defer free(*out);\n    \
         html(*out, \"<main>{cast(Html) (\\\"<a href=\\\\\\\"/missing/\\\\\\\">raw</a>\\\")}</main>\");\n    \
         w: Site_Writer;\n    init(*w, \"unused\", \"/\", true);\n    defer free(*w);\n    \
         write_page(*w, \"\", *out);\n    problems := check_links(*w);\n    \
         expect_equal(problems.count, 1);\n} @test\n",
    )
    .unwrap();
    let exe = dir.join("tests");
    let build = test_support::jaic!()
        .arg(&source)
        .arg("-exe")
        .arg(&exe)
        .arg("+Extensions/Testing/Discovery")
        .output()
        .unwrap();

    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
}

/// The plugin's message handler is reached through a procedure value, so it is checked only when
/// first called; the first TYPECHECKED message must still list the test it reads.
#[test]
fn test_discovery_lists_the_tests_of_the_first_typechecked_message() {
    let dir = TempDir::new("cli-plugins-discovery");
    let source = dir.join("tests.jai");

    std::fs::write(
        &source,
        "#import \"Basic\";\n#import \"Extensions/Testing\";\nadds :: () { expect(1 + 1 == 2); } @test\n",
    )
    .unwrap();
    let exe = dir.join("tests");
    let build = test_support::jaic!()
        .arg(&source)
        .arg("-exe")
        .arg(&exe)
        .arg("+Extensions/Testing/Discovery")
        .output()
        .unwrap();

    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let run = Command::new(&exe).output().unwrap();
    let stdout = String::from_utf8_lossy(&run.stdout);

    assert!(stdout.contains("1 passed, 0 failed"), "{stdout}");
}

/// An error in what jaic generates for `+Plugin` names the argument it came from, not an added
/// string.
#[test]
fn an_unknown_plugin_names_the_argument() {
    let dir = TempDir::new("cli-plug-unknown");

    dir.write("m.jai", "main :: () {}\n");
    let output = test_support::jaic!()
        .args(["m.jai", "-check", "+Nope"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(
        stderr.contains("module `Nope` not found, which `+Nope` asks for"),
        "{stderr}"
    );
    assert!(stderr.contains("<+Plugin metaprogram>"), "{stderr}");
}
