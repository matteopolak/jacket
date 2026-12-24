//! `jacket dep` never deletes commits, stashes or edits that exist only in a dependency's clone.
use dep_support::{Origin, Project, git, run_in};

use crate::dep_support;

const MODULE: &[(&str, &str)] = &[("module.jai", "answer :: 42;\n")];
const MANIFEST: &str = "[project]\nentry = [\"main.jai\"]\n[resolver]\nmin-release-age = \"0\"\n";

fn library(project: &Project, name: &str) -> Origin {
    let origin = Origin::new(&project.root, name, MODULE);

    origin.release("v1.0.0", &[]);
    origin
}

fn added(origin: &Origin, project: &Project) {
    let run = project.jacket(&["dep", "add", &format!("{}@^1", origin.url())]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
}

#[test]
fn removing_below_the_repository_top_keeps_the_top_projects_clone() {
    let project = Project::new(MANIFEST);
    let alpha = library(&project, "alpha");

    added(&alpha, &project);
    let sub = project.dir.join("sub");

    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(sub.join("jacket.toml"), MANIFEST).unwrap();

    // The clone at `.git/modules/modules/alpha` is the one the path below `sub` also spells.
    for args in [
        &["dep", "add", &format!("{}@^1", alpha.url())][..],
        &["dep", "remove", "alpha"],
    ] {
        let run = run_in(&sub, &project.root, args, &[]);

        assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    }

    let modules = project.dir.join(".git/modules");

    assert!(modules.join("modules/alpha/HEAD").is_file());
    assert!(!modules.join("sub/modules/alpha").exists());
}

#[test]
fn removing_a_dependency_keeps_its_other_branches_and_stashes() {
    for keep in [
        "branch",
        "stash",
        "branch, deinitialised",
        "detached commit",
    ] {
        let project = Project::new(MANIFEST);
        let alpha = library(&project, "alpha");

        added(&alpha, &project);
        git(&project.dir, &["commit", "-q", "-am", "alpha"]);
        let clone = project.dir.join("modules/alpha");

        if keep.starts_with("branch") {
            git(&clone, &["switch", "-q", "-c", "work"]);
            std::fs::write(clone.join("mine.jai"), "mine :: 1;\n").unwrap();
            git(&clone, &["add", "-A"]);
            git(&clone, &["commit", "-q", "-m", "mine"]);
            git(&clone, &["checkout", "-q", "--detach", "v1.0.0"]);
        } else if keep == "detached commit" {
            std::fs::write(clone.join("mine.jai"), "mine :: 1;\n").unwrap();
            git(&clone, &["add", "-A"]);
            git(&clone, &["commit", "-q", "-m", "mine"]);
            git(&clone, &["checkout", "-q", "--detach", "v1.0.0"]);
        } else {
            std::fs::write(clone.join("module.jai"), "answer :: 43;\n").unwrap();
            git(&clone, &["stash", "-q"]);
        }

        if keep.ends_with("deinitialised") {
            git(
                &project.dir,
                &["submodule", "deinit", "-q", "modules/alpha"],
            );
        }

        let run = project.jacket(&["dep", "remove", "alpha"]);

        assert_eq!(run.code, 2, "{keep}: {}{}", run.out, run.err);
        assert!(run.err.contains("work of your own"), "{keep}: {}", run.err);
        // No advice throws anything away: in an empty folder it would hit the project's own work.
        assert!(
            !run.err.contains("reset") && !run.err.contains("clean"),
            "{keep}: {}",
            run.err
        );

        if keep.ends_with("deinitialised") {
            let folder = run.err.replace('\\', "/");

            assert!(folder.contains(".git/modules/modules/alpha"), "{folder}");
        }

        assert!(
            project
                .dir
                .join(".git/modules/modules/alpha/HEAD")
                .is_file(),
            "{keep}"
        );
    }
}

#[test]
fn sharing_a_nested_copy_keeps_edits_made_in_it() {
    let project = Project::new(MANIFEST);
    let beta = library(&project, "beta");
    let alpha = Origin::new(&project.root, "alpha", MODULE);

    alpha.write(&[(
        "jacket.toml",
        &format!(
            "[dependencies]\nbeta = {{ git = \"{}\", version = \"^1\" }}\n",
            beta.url()
        ),
    )]);
    alpha.nest(&beta, "beta", "v1.0.0");
    alpha.release("v1.0.0", &[]);
    let manifest = |dedupe: bool| {
        std::fs::write(
            project.dir.join("jacket.toml"),
            project.toml().replace(
                &format!("dedupe = {}", !dedupe),
                &format!("dedupe = {dedupe}"),
            ),
        )
        .unwrap();
    };

    std::fs::write(
        project.dir.join("jacket.toml"),
        format!("{MANIFEST}dedupe = false\n"),
    )
    .unwrap();
    added(&alpha, &project);
    let edited = project.dir.join("modules/alpha/modules/beta/module.jai");

    added(&beta, &project);
    std::fs::write(&edited, "answer :: 7;\n").unwrap();
    manifest(true);
    let run = project.jacket(&["dep", "sync"]);

    assert_eq!(std::fs::read_to_string(&edited).unwrap(), "answer :: 7;\n");
    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
}

#[test]
fn a_removal_that_would_leave_an_unreadable_manifest_writes_nothing() {
    let project = Project::new(MANIFEST);
    let alpha = library(&project, "alpha");

    added(&alpha, &project);
    let spread = project
        .toml()
        .replace("version = \"^1\"", "version = \"\"\"\n^1\"\"\"");

    std::fs::write(project.dir.join("jacket.toml"), &spread).unwrap();
    let run = project.jacket(&["dep", "remove", "alpha"]);

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert_eq!(project.toml(), spread);
    assert!(project.dir.join("modules/alpha/module.jai").is_file());
}

#[test]
fn removing_a_dependency_keeps_the_work_of_a_nested_submodule_that_is_not_checked_out() {
    let project = Project::new(&format!("{MANIFEST}dedupe = false\n"));
    let beta = library(&project, "beta");
    let alpha = Origin::new(&project.root, "alpha", MODULE);

    alpha.nest(&beta, "beta", "v1.0.0");
    alpha.release("v1.0.0", &[]);
    added(&alpha, &project);
    let nested = project.dir.join("modules/alpha/modules/beta");

    git(&nested, &["switch", "-q", "-c", "work"]);
    std::fs::write(nested.join("mine.jai"), "mine :: 1;\n").unwrap();
    git(&nested, &["add", "-A"]);
    git(&nested, &["commit", "-q", "-m", "mine"]);
    git(&nested, &["checkout", "-q", "--detach", "v1.0.0"]);
    git(
        &project.dir.join("modules/alpha"),
        &["submodule", "deinit", "-q", "modules/beta"],
    );
    let run = project.jacket(&["dep", "remove", "alpha"]);

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(run.err.contains("work of your own"), "{}", run.err);
}

#[test]
fn a_shared_entry_that_cannot_be_edited_is_not_removed() {
    let project = Project::new(MANIFEST);
    let beta = library(&project, "beta");
    let alpha = Origin::new(&project.root, "alpha", MODULE);

    alpha.write(&[(
        "jacket.toml",
        &format!(
            "[dependencies]\nbeta = {{ git = \"{}\", version = \"^1\" }}\n",
            beta.url()
        ),
    )]);
    alpha.release("v1.0.0", &[]);
    added(&alpha, &project);
    let toml = project.toml();
    let line = toml.lines().find(|l| l.starts_with("beta = ")).unwrap();
    let table = format!(
        "[dependencies.beta]\n{}",
        line.trim_start_matches("beta = {")
            .trim_end_matches('}')
            .split(", ")
            .map(str::trim)
            .collect::<Vec<_>>()
            .join("\n")
    );
    let toml = format!("{}\n{table}\n", toml.replace(&format!("{line}\n"), ""));

    std::fs::write(project.dir.join("jacket.toml"), &toml).unwrap();
    let run = project.jacket(&["dep", "remove", "alpha"]);

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(project.dir.join("modules/beta/module.jai").is_file());
}
