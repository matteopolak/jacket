//! `jaic -interp` started by jacket (`jacket run -interp`) on a build file runs the
//! program it builds: the build file has no `main`, so the first executable workspace its `#run`
//! creates is interpreted.
use test_support::TempDir;

const BUILD: &str = r#"#import "Compiler";
build :: () {
    set_build_options_dc(.{ do_output = false });
    w := compiler_create_workspace("app");
    options := get_build_options(w);
    options.output_executable_name = "app";
    set_build_options(options, w);
    add_build_file("main.jai", w);
}
#run build();
"#;

const MAIN: &str = r#"#import "Basic";
main :: () {
    args := get_command_line_arguments();
    print("% %\n", args.count, args[args.count - 1]);
    exit(7);
}
"#;

#[test]
fn the_program_a_build_file_builds_is_interpreted_with_its_arguments() {
    let dir = TempDir::new("cli-build-file-interp");

    std::fs::write(dir.join("build.jai"), BUILD).unwrap();
    std::fs::write(dir.join("main.jai"), MAIN).unwrap();

    let output = test_support::jaic!()
        .env("JACKET_DRIVER", "jacket")
        .arg("-interp")
        .arg(dir.join("build.jai"))
        .args(["--", "one", "two"])
        .output()
        .unwrap();

    assert_eq!(String::from_utf8_lossy(&output.stdout), "3 two\n");
    assert_eq!(output.status.code(), Some(7));
}

#[test]
fn a_build_file_with_its_own_main_runs_that_main() {
    let dir = TempDir::new("cli-build-file-interp-main");
    let build =
        format!("{BUILD}#import \"Basic\";\nmain :: () {{ print(\"the build file\\n\"); }}\n");

    std::fs::write(dir.join("build.jai"), build).unwrap();
    std::fs::write(dir.join("main.jai"), MAIN).unwrap();

    let output = test_support::jaic!()
        .env("JACKET_DRIVER", "jacket")
        .arg("-interp")
        .arg(dir.join("build.jai"))
        .output()
        .unwrap();

    assert_eq!(String::from_utf8_lossy(&output.stdout), "the build file\n");
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn jaic_itself_writes_what_a_build_file_builds_and_runs_nothing() {
    let dir = TempDir::new("cli-build-file-interp-jaic");

    std::fs::write(dir.join("build.jai"), BUILD).unwrap();
    std::fs::write(dir.join("main.jai"), MAIN).unwrap();

    let output = test_support::jaic!()
        .arg("-interp")
        .arg(dir.join("build.jai"))
        .output()
        .unwrap();

    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
    assert_eq!(output.status.code(), Some(0));
}
