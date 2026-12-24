//! What is left of a workspace after `compiler_destroy_workspace`.
use test_support::TempDir;

fn run(body: &str) -> (bool, String) {
    let dir = TempDir::new("destroyed-workspaces");
    let program = format!(
        r#"#import "Basic";
#import "Compiler";

#run {{
    w := compiler_create_workspace("gone");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string("main :: () {{}}", w);
    compiler_wait_for_message();
    compiler_destroy_workspace(w);
{body}
}}

main :: () {{}}
"#
    );

    dir.write("build.jai", &program);
    let output = test_support::jaic!()
        .current_dir(dir.path())
        .args(["build.jai", "-check", "-no_color"])
        .output()
        .unwrap();

    (
        output.status.success(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn no_message_of_it_arrives_any_more() {
    let (ok, stderr) = run(r"    assert(!compiler_wait_for_message());");

    assert!(ok, "{stderr}");
}

/// The build program that destroys its workspace once everything is type-checked leaves no
/// executable behind.
#[test]
fn nothing_is_written_for_it() {
    let dir = TempDir::new("destroyed-workspaces-output");

    dir.write(
        "build.jai",
        r#"#import "Compiler";

#run {
    w := compiler_create_workspace("gone");
    options := get_build_options(w);
    options.output_executable_name = "unwanted";
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string("main :: () {}", w);

    while true {
        message := compiler_wait_for_message();
        if message.kind != .PHASE continue;
        if (cast(*Message_Phase) message).phase == .TYPECHECKED_ALL_WE_CAN break;
    }

    compiler_destroy_workspace(w);
}

main :: () {}
"#,
    );
    let output = test_support::jaic!()
        .current_dir(dir.path())
        .args(["build.jai", "-exe", "built"])
        .output()
        .unwrap();

    assert!(output.status.success(), "{output:?}");
    assert!(!dir.path().join("unwanted").exists());
}

#[test]
fn adding_source_to_it_says_it_was_destroyed() {
    let (ok, stderr) = run(r#"    add_build_string("x :: 1;", w);"#);

    assert!(!ok, "{stderr}");
    assert!(
        stderr.contains("workspace `gone` was destroyed"),
        "{stderr}"
    );
}
