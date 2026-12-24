//! Ours: a program a metaprogram builds shows its warnings, as one jaic is given does, and a
//! denied one stops it before it is written.
use std::path::Path;
use std::process::{Command, Output};

use test_support::TempDir;

/// A build file and the program it builds, which narrows a shift and leaves a name unused.
fn project(intercept: bool) -> TempDir {
    let dir = TempDir::new(&format!("workspace-warnings-{intercept}"));
    let drive = if intercept {
        "compiler_begin_intercept(w);
    add_build_file(\"program.jai\", w);
    while compiler_wait_for_message().kind != .COMPLETE {}
    compiler_end_intercept(w);"
    } else {
        "add_build_file(\"program.jai\", w);"
    };
    let build = format!(
        "#import \"Compiler\";\n#run {{\n    set_build_options_dc(.{{ do_output = false }});\n    \
         w := compiler_create_workspace(\"program\");\n    {drive}\n}}\n"
    );

    std::fs::write(dir.join("build.jai"), build).unwrap();
    std::fs::write(
        dir.join("program.jai"),
        "main :: () { b: u8 = 1; wide := cast(int) b << 8; }\n",
    )
    .unwrap();
    dir
}

fn jaic(dir: &Path, args: &[&str]) -> Output {
    let mut command: Command = test_support::jaic!();

    command
        .args(args)
        .current_dir(dir)
        .env_remove("JACKET_PROJECT")
        .output()
        .unwrap()
}

fn text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn a_built_programs_warnings_are_shown_and_can_be_denied() {
    for intercept in [false, true] {
        let dir = project(intercept);
        let program = dir.join(if cfg!(windows) {
            "program.exe"
        } else {
            "program"
        });
        let shown = jaic(&dir, &["build.jai"]);

        assert!(shown.status.success(), "{}", text(&shown));
        assert_eq!(
            text(&shown).matches("cast-shift-precedence").count(),
            1,
            "{}",
            text(&shown)
        );
        assert!(program.exists());
        std::fs::remove_file(&program).unwrap();

        let allowed = jaic(&dir, &["-A", "cast-shift-precedence", "build.jai"]);

        assert!(
            !text(&allowed).contains("cast-shift-precedence"),
            "{}",
            text(&allowed)
        );
        std::fs::remove_file(&program).unwrap();

        let denied = jaic(&dir, &["-D", "cast-shift-precedence", "build.jai"]);

        assert!(!denied.status.success(), "{}", text(&denied));
        assert!(
            text(&denied).contains("error[cast-shift-precedence]"),
            "{}",
            text(&denied)
        );
        assert!(
            !program.exists(),
            "a denied warning stops the build before it writes"
        );
    }
}
