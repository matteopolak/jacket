//! `jacket new` and `jacket init` start a git repository, unless the folder is already in one, so
//! `jacket dep add` works in a new project.
use std::path::Path;
use std::process::{Command, Output};

use test_support::TempDir;

fn jacket(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_jacket"));

    command.args(args).current_dir(dir).env_remove("NO_COLOR");
    command
}

fn run(dir: &Path, args: &[&str]) -> Output {
    jacket(dir, args).output().expect("start jacket")
}

fn text(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn git(dir: &Path, args: &[&str]) {
    let done = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
        .status()
        .expect("start git");

    assert!(done.success(), "git {args:?}");
}

#[test]
fn a_new_project_takes_a_dependency_at_once() {
    let root = TempDir::new("jacket-new-repository");
    let library = root.join("words");

    std::fs::create_dir(&library).unwrap();
    std::fs::write(library.join("module.jai"), "hello :: () {}\n").unwrap();
    git(&library, &["init", "--quiet"]);
    git(&library, &["add", "."]);
    git(&library, &["commit", "--quiet", "-m", "a module"]);

    let made = run(&root, &["new", "app"]);

    assert!(made.status.success(), "{}", text(&made));
    assert!(root.join("app/.git").is_dir(), "{}", text(&made));

    let added = run(
        &root.join("app"),
        &["dep", "add", "../words", "--min-release-age", "0"],
    );

    assert!(added.status.success(), "{}", text(&added));
}

#[test]
fn a_project_inside_a_repository_gets_no_repository_of_its_own() {
    let root = TempDir::new("jacket-new-inside-repository");

    git(&root, &["init", "--quiet"]);

    let made = run(&root, &["new", "tools/app"]);

    assert!(made.status.success(), "{}", text(&made));
    assert!(!root.join("tools/app/.git").exists());

    let folder = root.join("other");

    std::fs::create_dir(&folder).unwrap();
    let started = run(&folder, &["init"]);

    assert!(started.status.success(), "{}", text(&started));
    assert!(!folder.join(".git").exists());
}

#[test]
fn init_starts_a_repository_and_no_git_leaves_it_out() {
    let root = TempDir::new("jacket-init-repository");
    let with = root.join("with");
    let without = root.join("without");

    std::fs::create_dir(&with).unwrap();
    std::fs::create_dir(&without).unwrap();
    assert!(run(&with, &["init"]).status.success());
    assert!(with.join(".git").is_dir());
    assert!(run(&without, &["init", "--no-git"]).status.success());
    assert!(!without.join(".git").exists());
}

#[test]
fn without_git_new_says_how_to_install_it_and_makes_nothing() {
    let root = TempDir::new("jacket-new-without-git");
    let empty = root.join("empty-path");

    std::fs::create_dir(&empty).unwrap();
    let made = jacket(&root, &["new", "app"])
        .env("PATH", &empty)
        .output()
        .expect("start jacket");
    let said = text(&made);

    assert!(!made.status.success(), "{said}");
    assert!(said.contains("`git` is not installed"), "{said}");
    assert!(said.contains("--no-git"), "{said}");
    assert!(!root.join("app").exists());

    let without = jacket(&root, &["new", "app", "--no-git"])
        .env("PATH", &empty)
        .output()
        .expect("start jacket");

    assert!(without.status.success(), "{}", text(&without));
}

/// Names Windows cannot give a folder are refused on every system, for projects and
/// dependencies.
#[test]
fn a_name_windows_reserves_is_refused() {
    let root = TempDir::new("jacket-reserved-name");

    for name in ["CON", "nul", "Com1"] {
        let made = run(&root, &["new", name]);

        assert!(!made.status.success(), "{name}: {}", text(&made));
        assert!(text(&made).contains("reserves"), "{}", text(&made));
    }

    assert!(run(&root, &["new", "app"]).status.success());
    let added = run(
        &root.join("app"),
        &["dep", "add", "../words", "--name", "CON"],
    );

    assert!(!added.status.success(), "{}", text(&added));
    assert!(text(&added).contains("reserves"), "{}", text(&added));
}
