//! `jacket run` on a build that writes several programs runs none of them until `--bin` names one.
use std::path::Path;
use std::process::Command;

use test_support::{TempDir, toolchain};

const BUILD: &str = r#"#import "Compiler";

program :: (name: string) {
    w := compiler_create_workspace(name);
    options := get_build_options(w);
    options.output_executable_name = name;
    set_build_options(options, w);
    add_build_file(tprint("%.jai", name), w);
}

build :: () {
    set_build_options_dc(.{ do_output = false });
    program("client");
    program("server");
}

#import "Basic";
#run build();
"#;

fn project(temp: &TempDir) {
    temp.write("jacket.toml", "[project]\nentry = \"build.jai\"\n");
    temp.write("build.jai", BUILD);

    for name in ["client", "server"] {
        temp.write(
            &format!("{name}.jai"),
            format!("#import \"Basic\";\nmain :: () {{ print(\"I am {name}\\n\"); }}\n"),
        );
    }
}

fn run(temp: &TempDir, args: &[&str]) -> (Option<i32>, String, String) {
    let jacket = Path::new(env!("CARGO_BIN_EXE_jacket"));
    let _ = toolchain::paired_jaic(jacket);
    let out = Command::new(jacket)
        .arg("run")
        .args(args)
        .current_dir(temp.path())
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .output()
        .expect("start jacket");

    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn several_programs_are_listed_and_bin_picks_one() {
    listed_and_picked(&[]);
}

#[test]
fn several_programs_are_listed_and_bin_picks_one_when_interpreting() {
    listed_and_picked(&["-interp"]);
}

fn listed_and_picked(mode: &[&str]) {
    let temp = TempDir::new("jacket-run-bin");

    project(&temp);
    let run = |temp: &TempDir, args: &[&str]| run(temp, &[mode, args].concat());
    let (code, stdout, stderr) = run(&temp, &[]);
    let typed = [&["jacket", "run"], mode].concat().join(" ");

    assert_eq!(code, Some(2), "{stderr}");
    assert!(!stdout.contains("I am"), "{stdout}");
    assert!(
        stderr.contains(&format!("{typed} --bin client")),
        "{stderr}"
    );
    assert!(
        stderr.contains(&format!("{typed} --bin server")),
        "{stderr}"
    );

    let (code, stdout, stderr) = run(&temp, &["--bin", "client"]);

    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(stdout, "I am client\n");

    let (code, stdout, stderr) = run(&temp, &["--bin=server", "--", "--bin", "client"]);

    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(stdout, "I am server\n");

    // A program of its own is the only one there is, and `--bin` still has to name it.
    let (code, stdout, stderr) = run(&temp, &["--bin", "client", "client.jai"]);

    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(stdout, "I am client\n");
    let (code, _, stderr) = run(&temp, &["--bin", "nobody", "client.jai"]);

    assert_eq!(code, Some(2), "{stderr}");
    assert!(stderr.contains("no program named `nobody`"), "{stderr}");

    let (code, _, stderr) = run(&temp, &["--bin", "nobody"]);

    assert_eq!(code, Some(2), "{stderr}");
    assert!(stderr.contains("no program named `nobody`"), "{stderr}");
    assert!(stderr.contains("client, server"), "{stderr}");
}
