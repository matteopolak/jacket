//! No option may write over a file the compile read.

use std::env::consts::EXE_SUFFIX;

use test_support::TempDir;

/// Runs jaic in `dir` and checks that it refuses, leaving every file of `sources` as it was.
fn refuses(dir: &TempDir, sources: &[(&str, &str)], args: &[&str]) {
    for (name, text) in sources {
        std::fs::write(dir.join(name), text).unwrap();
    }

    let output = test_support::jaic!()
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(!output.status.success(), "{args:?}: {stderr}");
    assert!(
        stderr.contains("is a source file of this program"),
        "{args:?}: {stderr}"
    );

    for (name, text) in sources {
        assert_eq!(
            std::fs::read_to_string(dir.join(name)).unwrap(),
            *text,
            "{args:?} changed {name}"
        );
    }
}

const MAIN: &str = "#load \"helper.jai\";\nmain :: () { helper(); }\n";
const HELPER: &str = "helper :: () {}\n";

#[test]
fn an_output_does_not_overwrite_a_source_file() {
    let dir = TempDir::new("cli-output-over-source");
    let sources = [("main.jai", MAIN), ("helper.jai", HELPER)];

    refuses(&dir, &sources, &["main.jai", "-exe", "helper.jai"]);
    refuses(&dir, &sources, &["main.jai", "-exe", "main.jai"]);
    // A source named as an executable is named (no extension on Unix) names its own program.
    let tool = format!("tool{EXE_SUFFIX}");

    refuses(&dir, &[(&tool, "main :: () {}\n")], &[&tool]);
}

#[test]
fn the_other_written_files_do_not_overwrite_a_source_file() {
    let dir = TempDir::new("cli-listing-over-source");
    let sources = [("main.jai", MAIN), ("helper.jai", HELPER)];

    refuses(&dir, &sources, &["main.jai", "-emit_ir", "helper.jai"]);
    refuses(&dir, &sources, &["main.jai", "-deps_file", "main.jai"]);
    refuses(
        &dir,
        &sources,
        &["main.jai", "-check", "-emit_references", "helper.jai"],
    );
}

#[test]
fn a_workspace_output_does_not_overwrite_its_source_file() {
    let dir = TempDir::new("cli-workspace-output-over-source");
    let program = format!("program{EXE_SUFFIX}");
    let meta = r#"#import "Compiler";
#run {
    set_build_options_dc(.{do_output = false});
    w := compiler_create_workspace("target");
    options := get_build_options(w);
    options.output_executable_name = "program";
    options.output_path = ".";
    set_build_options(options, w);
    add_build_file("SOURCE", w);
}
"#
    .replace("SOURCE", &program);

    refuses(
        &dir,
        &[("meta.jai", &meta), (&program, "main :: () {}\n")],
        &["meta.jai"],
    );
}
