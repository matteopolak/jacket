//! Workspaces and `jacket dep`: a repository of several modules, each added by its package
//! name from one shared checkout, and a project that is itself a workspace.
use dep_support::{Origin, Project};

use crate::dep_support;

const FOO: &str = "[package]\nname = \"Foo\"\nversion = \"1.0.0\"\n";
const BAR: &str = "[package]\nname = \"Bar\"\nversion = \"0.3.0\"\n";

/// A repository with modules `Foo` and `Bar`, both tagged on the one release commit.
fn monorepo(project: &Project) -> Origin {
    let origin = Origin::new(
        &project.root,
        "mono",
        &[("jacket.toml", "[workspace]\nmembers = [\"modules/*\"]\n")],
    );

    origin.release(
        "Foo-v1.0.0",
        &[
            ("modules/Foo/jacket.toml", FOO),
            ("modules/Foo/module.jai", "foo :: 1;\n"),
            ("modules/Bar/jacket.toml", BAR),
            ("modules/Bar/module.jai", "bar :: 2;\n"),
        ],
    );
    origin.tag("Bar-v0.3.0");
    origin
}

fn project() -> Project {
    Project::waived("[project]\nentry = [\"main.jai\"]\n")
}

fn submodules(project: &Project) -> usize {
    std::fs::read_to_string(project.dir.join(".gitmodules"))
        .unwrap_or_default()
        .matches("[submodule ")
        .count()
}

#[test]
fn one_member_of_a_multi_module_repository_is_added_by_its_package_name() {
    let project = project();
    let origin = monorepo(&project);
    let run = project.jacket(&["dep", "add", &format!("{}#Foo", origin.url())]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    assert!(
        project
            .dir
            .join("modules/mono/modules/Foo/module.jai")
            .is_file()
    );
    let toml = project.toml();

    assert!(toml.contains("Foo = { git = "), "{toml}");
    assert!(toml.contains("version = \"^1.0.0\""), "{toml}");
    assert!(toml.contains("path = \"modules/mono\""), "{toml}");
    assert!(toml.contains("module = \"modules/Foo\""), "{toml}");
    assert!(toml.contains("tag-prefix = \"Foo-\""), "{toml}");
    assert!(!toml.contains("Bar"), "{toml}");
    assert!(
        run.out.contains("added Foo") && run.out.contains("version    Foo-v1.0.0"),
        "{}",
        run.out
    );
}

#[test]
fn two_members_of_one_repository_share_one_submodule() {
    let project = project();
    let origin = monorepo(&project);

    for member in ["Foo", "Bar"] {
        let run = project.jacket(&["dep", "add", &format!("{}#{member}", origin.url())]);

        assert_eq!(run.code, 0, "{member}: {}{}", run.out, run.err);
    }

    assert_eq!(submodules(&project), 1);
    let toml = project.toml();

    assert!(
        toml.contains("Foo = {") && toml.contains("Bar = {"),
        "{toml}"
    );
    assert!(toml.contains("tag-prefix = \"Bar-\""), "{toml}");
    assert!(!project.dir.join("modules/Bar").exists());
    let check = project.jacket(&["dep", "check", "--offline"]);

    assert_eq!(check.code, 0, "{}{}", check.out, check.err);
}

#[test]
fn a_member_with_no_release_at_the_shared_commit_is_refused() {
    let project = project();
    let origin = monorepo(&project);

    origin.release("Bar-v0.4.0", &[("modules/Bar/module.jai", "bar :: 3;\n")]);
    let first = project.jacket(&["dep", "add", &format!("{}#Foo@Foo-v1.0.0", origin.url())]);

    assert_eq!(first.code, 0, "{}{}", first.out, first.err);
    let second = project.jacket(&["dep", "add", &format!("{}#Bar@^0.4", origin.url())]);

    assert_ne!(second.code, 0);
    assert!(
        second.err.contains("one commit") && second.err.contains("Bar"),
        "{}",
        second.err
    );
    assert!(!project.toml().contains("Bar = {"), "{}", project.toml());
    assert_eq!(submodules(&project), 1);
}

#[test]
fn a_workspace_repository_needs_a_member_name() {
    let project = project();
    let origin = monorepo(&project);
    let run = project.jacket(&["dep", "add", &origin.url()]);

    assert_ne!(run.code, 0);
    assert!(
        run.err.contains("Foo") && run.err.contains("Bar") && run.err.contains("workspace"),
        "{}",
        run.err
    );
    assert_eq!(submodules(&project), 0);
    let unknown = project.jacket(&["dep", "add", &format!("{}#Nope", origin.url())]);

    assert_ne!(unknown.code, 0);
    assert!(unknown.err.contains("Nope"), "{}", unknown.err);
    assert_eq!(submodules(&project), 0);
}

#[test]
fn the_shared_submodule_stays_until_its_last_member_is_removed() {
    let project = project();
    let origin = monorepo(&project);

    for member in ["Foo", "Bar"] {
        assert_eq!(
            project
                .jacket(&["dep", "add", &format!("{}#{member}", origin.url())])
                .code,
            0
        );
    }

    let run = project.jacket(&["dep", "remove", "Foo"]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    assert!(
        project
            .dir
            .join("modules/mono/modules/Bar/module.jai")
            .is_file()
    );
    assert_eq!(submodules(&project), 1);
    assert_eq!(project.jacket(&["dep", "remove", "Bar"]).code, 0);
    assert_eq!(submodules(&project), 0);
    assert!(!project.dir.join("modules/mono").exists());
}

#[test]
fn update_moves_every_member_of_a_repository_together() {
    let project = project();
    let origin = monorepo(&project);

    for member in ["Foo", "Bar"] {
        assert_eq!(
            project
                .jacket(&["dep", "add", &format!("{}#{member}", origin.url())])
                .code,
            0
        );
    }

    origin.release("Foo-v1.1.0", &[("modules/Foo/module.jai", "foo :: 11;\n")]);
    let split = project.jacket(&["dep", "update", "Foo"]);

    assert_ne!(split.code, 0, "{}{}", split.out, split.err);
    assert!(
        split.err.contains("Bar") && split.err.contains("one commit"),
        "{}",
        split.err
    );
    origin.tag("Bar-v0.3.1");
    let run = project.jacket(&["dep", "update"]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    let text =
        std::fs::read_to_string(project.dir.join("modules/mono/modules/Foo/module.jai")).unwrap();

    assert!(text.contains("foo :: 11"), "{text}");
}

#[test]
fn dependencies_of_a_workspace_are_pinned_once_at_its_root() {
    let project =
        Project::waived("[workspace]\nmembers = [\"apps/*\"]\n[workspace.lint]\nmax-nesting = 3\n");
    let origin = Origin::new(&project.root, "json", &[("module.jai", "j :: 1;\n")]);

    origin.release("v1.0.0", &[]);
    std::fs::create_dir_all(project.dir.join("apps/app")).unwrap();
    std::fs::write(
        project.dir.join("apps/app/jacket.toml"),
        "[dependencies]\njson = { workspace = true }\n",
    )
    .unwrap();
    let run = dep_support::run_in(
        &project.dir.join("apps/app"),
        &project.root,
        &["dep", "add", &origin.url()],
        &[],
    );

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    let toml = project.toml();

    assert!(
        toml.contains("[workspace.dependencies]\njson = { git = "),
        "{toml}"
    );
    assert!(!toml.contains("\n[dependencies]"), "{toml}");
    assert!(project.dir.join("modules/json/module.jai").is_file());
    assert!(!project.dir.join("apps/app/modules").exists());
    let member = std::fs::read_to_string(project.dir.join("apps/app/jacket.toml")).unwrap();

    assert!(member.contains("workspace = true"), "{member}");
    let list = project.jacket(&["dep", "list", "--offline"]);

    assert_eq!(list.code, 0, "{}{}", list.out, list.err);
    assert!(list.out.contains("json"), "{}", list.out);

    // A member still takes it: removing the pin would leave that line naming nothing.
    let refused = project.jacket(&["dep", "remove", "json"]);

    assert_ne!(refused.code, 0, "{}", refused.out);
    assert!(
        refused.err.contains("apps/app/jacket.toml"),
        "{}",
        refused.err
    );
    assert_eq!(project.toml(), toml);
    assert!(project.dir.join("modules/json/module.jai").is_file());

    // A line that names no pin, however it got there.
    std::fs::write(
        project.dir.join("apps/app/jacket.toml"),
        "[dependencies]\njson = { workspace = true }\nghost = { workspace = true }\n",
    )
    .unwrap();
    let check = project.jacket(&["dep", "check", "--offline"]);

    assert_eq!(check.code, 1, "{}{}", check.out, check.err);
    assert!(
        check.err.contains("ghost") && check.err.contains("apps/app/jacket.toml"),
        "{}",
        check.err
    );

    std::fs::write(project.dir.join("apps/app/jacket.toml"), "").unwrap();
    let removed = project.jacket(&["dep", "remove", "json"]);

    assert_eq!(removed.code, 0, "{}{}", removed.out, removed.err);
}

/// Corpus repositories have no `jacket.toml`: their modules sit under `modules/`.
fn plain_repository(project: &Project) -> Origin {
    let origin = Origin::new(
        &project.root,
        "plain",
        &[
            ("modules/Alpha/module.jai", "alpha :: 1;\n"),
            ("modules/Beta/module.jai", "beta :: 2;\n"),
            ("README.md", "a library\n"),
        ],
    );

    origin.release("v1.2.0", &[]);
    origin
}

#[test]
fn modules_of_a_repository_without_a_jacket_toml_are_found_under_modules() {
    let project = project();
    let origin = plain_repository(&project);

    for module in ["Alpha", "Beta"] {
        let run = project.jacket(&["dep", "add", &format!("{}#{module}", origin.url())]);

        assert_eq!(run.code, 0, "{module}: {}{}", run.out, run.err);
    }

    assert_eq!(submodules(&project), 1);
    let toml = project.toml();

    assert!(
        toml.contains("Alpha = {") && toml.contains("Beta = {"),
        "{toml}"
    );
    assert!(toml.contains("module = \"modules/Alpha\""), "{toml}");
    assert!(toml.contains("version = \"^1.2.0\""), "{toml}");
    assert!(
        !toml.contains("tag-prefix"),
        "the repository tags itself as a whole: {toml}"
    );
    assert_eq!(project.jacket(&["dep", "check", "--offline"]).code, 0);
    let unknown = project.jacket(&["dep", "add", &format!("{}#Gamma", origin.url())]);

    assert_ne!(unknown.code, 0);
    assert!(
        unknown.err.contains("Gamma")
            && unknown.err.contains("Alpha")
            && unknown.err.contains("Beta"),
        "{}",
        unknown.err
    );
}

#[test]
fn modules_of_a_plain_repository_are_shared_by_dedupe_with_their_requirers() {
    let project = project();
    let origin = plain_repository(&project);
    let app = Origin::new(
        &project.root,
        "app",
        &[
            ("module.jai", "app :: 1;\n"),
            (
                "jacket.toml",
                &format!(
                    "[dependencies]\nAlpha = {{ git = \"{}\", version = \"^1.0\", path = \"modules/plain\", module = \"modules/Alpha\" }}\n",
                    origin.url()
                ),
            ),
        ],
    );

    app.release("v1.0.0", &[]);
    let alpha = project.jacket(&["dep", "add", &format!("{}#Alpha", origin.url())]);

    assert_eq!(alpha.code, 0, "{}{}", alpha.out, alpha.err);
    let run = project.jacket(&["dep", "add", &app.url()]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    assert_eq!(
        submodules(&project),
        2,
        "{}",
        std::fs::read_to_string(project.dir.join(".gitmodules")).unwrap()
    );
    let check = project.jacket(&["dep", "check", "--offline"]);

    assert_eq!(check.code, 0, "{}{}", check.out, check.err);
}

#[test]
fn an_internal_member_is_refused_by_name_and_left_out_of_the_lists() {
    let project = project();
    let origin = Origin::new(
        &project.root,
        "internal",
        &[(
            "jacket.toml",
            "[workspace]\nmembers = [\"modules/*\", \"examples/Shared_Helpers\"]\n",
        )],
    );

    origin.release(
        "v1.0.0",
        &[
            ("modules/Foo/jacket.toml", FOO),
            ("modules/Foo/module.jai", "foo :: 1;\n"),
            (
                "examples/Shared_Helpers/jacket.toml",
                "[package]\nname = \"Shared_Helpers\"\npublish = false\n",
            ),
            ("examples/Shared_Helpers/module.jai", "support :: 1;\n"),
        ],
    );
    let refused = project.jacket(&["dep", "add", &format!("{}#Shared_Helpers", origin.url())]);

    assert_ne!(refused.code, 0);
    assert!(
        refused.err.contains("Shared_Helpers") && refused.err.contains("publish = false"),
        "{}",
        refused.err
    );
    assert!(
        !refused.err.contains("its members are Shared_Helpers"),
        "{}",
        refused.err
    );
    assert_eq!(submodules(&project), 0);
    assert!(
        !project.toml().contains("Shared_Helpers"),
        "{}",
        project.toml()
    );
    let unnamed = project.jacket(&["dep", "add", &origin.url()]);

    assert_ne!(unnamed.code, 0);
    assert!(
        unnamed.err.contains("Foo") && !unnamed.err.contains("Shared_Helpers"),
        "{}",
        unnamed.err
    );
}

/// A repository whose `[workspace] modules` names `stdlib`, holding the nested module
/// `Extensions/Toml` and no `jacket.toml` of its own for it.
fn nested_repository(project: &Project, roots: &str) -> Origin {
    let origin = Origin::new(
        &project.root,
        "nested",
        &[
            ("jacket.toml", &format!("[workspace]\nmodules = {roots}\n")),
            ("stdlib/Extensions/Toml/module.jai", "toml :: 1;\n"),
            ("stdlib/Extensions/Toml/build.jai", "build :: 2;\n"),
        ],
    );

    origin.release("v0.2.0", &[]);
    origin
}

#[test]
fn a_nested_module_is_found_through_a_workspace_module_root() {
    let project = project();
    let origin = nested_repository(&project, "[\"stdlib\"]");
    let run = project.jacket(&["dep", "add", &format!("{}#Extensions/Toml", origin.url())]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    let toml = project.toml();

    assert!(
        toml.contains("module = \"stdlib/Extensions/Toml\""),
        "{toml}"
    );
    assert!(toml.contains("\"Extensions/Toml\" = {"), "{toml}");
    assert_eq!(project.jacket(&["dep", "check", "--offline"]).code, 0);
}

#[test]
fn a_module_root_outside_the_repository_is_refused_naming_the_file() {
    let project = project();
    let origin = nested_repository(&project, "[\"../elsewhere\"]");
    let run = project.jacket(&["dep", "add", &format!("{}#Extensions/Toml", origin.url())]);

    assert_ne!(run.code, 0, "{}{}", run.out, run.err);
    assert!(
        run.err.contains("jacket.toml") && run.err.contains("../elsewhere"),
        "{}",
        run.err
    );
}

/// A module taken alone from a repository brings what its own member requires, not only what the
/// repository's root does.
#[test]
fn a_members_dependencies_reach_a_program_that_takes_only_that_module() {
    let project = project();
    let bar = Origin::new(
        project.root.path(),
        "needed",
        &[("module.jai", "needed :: 3;\n")],
    );

    bar.tag("v1.2.0");
    let origin = Origin::new(
        project.root.path(),
        "parts",
        &[("jacket.toml", "[workspace]\nmembers = [\"modules/*\"]\n")],
    );
    let manifest = format!(
        "[package]\nname = \"Foo\"\n\n[dependencies]\nneeded = {{ git = \"{}\", version = \"^1\" }}\n",
        bar.url()
    );

    origin.release(
        "v1.0.0",
        &[
            ("modules/Foo/jacket.toml", &manifest),
            (
                "modules/Foo/module.jai",
                "#import \"needed\";\nfoo :: needed;\n",
            ),
        ],
    );

    let run = project.jacket(&["dep", "add", &format!("{}#Foo", origin.url())]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    let toml = project.toml();

    assert!(toml.contains("needed = { git = "), "{toml}");
    assert!(toml.contains("shared = true"), "{toml}");
    assert!(project.dir.join("modules/needed/module.jai").is_file());
}
