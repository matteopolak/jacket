//! `-p/--package` and the settings a member inherits from its workspace, through the binary.
use test_support::TempDir;

use crate::dep_support::run_in;

fn workspace() -> TempDir {
    let dir = TempDir::new("workspace-cli");

    dir.write(
        "jacket.toml",
        "[workspace]\nmembers = [\"modules/*\"]\n\
         [workspace.profile.ci]\ninherits = \"release\"\nopt-level = 3\nruntime-checks = true\n",
    );
    dir.write(
        "modules/Foo/jacket.toml",
        "[package]\nname = \"Foo\"\n[profile.ci]\nopt-level = 1\n",
    );
    dir.write("modules/Bar/jacket.toml", "[package]\nname = \"Bar\"\n");
    dir
}

#[test]
fn a_package_runs_from_its_folder_and_inherits_the_workspace_profile() {
    let dir = workspace();
    let bar = run_in(
        &dir,
        &dir,
        &["build", "-p", "Bar", "--profile", "ci", "--print-profile"],
        &[],
    );

    assert_eq!(bar.code, 0, "{}{}", bar.out, bar.err);
    assert!(
        bar.out.contains("opt-level") && bar.out.contains('3'),
        "{}",
        bar.out
    );
    let foo = run_in(
        &dir,
        &dir,
        &[
            "build",
            "--package=Foo",
            "--profile",
            "ci",
            "--print-profile",
        ],
        &[],
    );

    assert_eq!(foo.code, 0, "{}{}", foo.out, foo.err);
    assert_ne!(
        foo.out, bar.out,
        "Foo's own opt-level wins over the workspace's"
    );
}

#[test]
fn an_unknown_package_names_the_ones_there_are() {
    let dir = workspace();
    let run = run_in(&dir, &dir, &["build", "-p", "Nope", "--print-profile"], &[]);

    assert_eq!(run.code, 2);
    assert!(
        run.err.contains("no package `Nope`") && run.err.contains("Bar") && run.err.contains("Foo"),
        "{}",
        run.err
    );
}

#[test]
fn a_package_can_be_chosen_from_inside_another_member() {
    let dir = workspace();
    let run = run_in(
        &dir.join("modules/Foo"),
        &dir,
        &["build", "-p", "Bar", "--profile", "ci", "--print-profile"],
        &[],
    );

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
}

#[test]
fn a_package_flag_outside_a_workspace_is_an_error() {
    let dir = TempDir::new("workspace-cli-none");

    dir.write("jacket.toml", "");
    let run = run_in(&dir, &dir, &["build", "-p", "x", "--print-profile"], &[]);

    assert_eq!(run.code, 2);
    assert!(run.err.contains("needs a workspace"), "{}", run.err);
}
