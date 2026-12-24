//! What a metaprogram hands to `provide_import` for a module that was not found.
use test_support::TempDir;

/// A build program that answers the failed import of `Nope` with a file, giving its path from
/// another directory than the one it is in by the time the workspace loads it.
fn build_program(path: &str) -> String {
    format!(
        r##"#import "Basic";
#import "Compiler";
#import "File";

#run {{
    w := compiler_create_workspace("provided");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string("#import \"Nope\"; main :: () {{ x := supplied; }}", w);

    while true {{
        message := compiler_wait_for_message();
        if message.kind == .COMPLETE break;
        if message.kind == .FAILED_IMPORT {{
            set_working_directory("other");
            provide_import(w, cast(*Message_Failed_Import) message, .PATH_TO_FILE, "{path}");
            set_working_directory("..");
        }}
    }}

    compiler_end_intercept(w);
}}

main :: () {{}}
"##
    )
}

fn check(path: &str) -> std::process::Output {
    let dir = TempDir::new("provided-imports");

    dir.write_all(&[
        ("build.jai", &build_program(path)),
        ("other/supplied.jai", "supplied :: 1;\n"),
    ]);
    test_support::jaic!()
        .current_dir(dir.path())
        .args(["build.jai", "-check", "-no_color"])
        .output()
        .unwrap()
}

#[test]
fn a_relative_path_starts_from_the_directory_it_was_given_in() {
    let output = check("supplied.jai");
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{stderr}");
}

#[test]
fn a_provided_file_that_does_not_exist_is_named() {
    let output = check("misspelled.jai");
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(!output.status.success(), "{stderr}");
    assert!(
        stderr.contains("the build program provided") && stderr.contains("misspelled.jai"),
        "{stderr}"
    );
}
