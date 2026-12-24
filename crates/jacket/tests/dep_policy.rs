//! The release-age policy against a fake forge on localhost. Git remotes are local bare
//! repositories that `url.<path>.insteadOf` presents as GitHub, GitLab and Codeberg.
use dep_support::forge::Forge;
use dep_support::{Origin, Project, Run};

use crate::dep_support;

const HOUR: i64 = 3600;
const DAY: i64 = 24 * HOUR;

/// A project whose `[resolver]` asks for three days, and an origin standing in for
/// `github.com/someone/lib` with `tags` (name, age in seconds).
struct World {
    project: Project,
    origin: Origin,
    forge: Forge,
}

impl World {
    fn new(resolver: &str, tags: &[(&str, i64)]) -> Self {
        let project = Project::new(&format!("[resolver]\n{resolver}"));
        let origin = Origin::new(&project.root, "lib", &[("module.jai", "x :: 0;\n")]);
        let forge = Forge::start();

        for (tag, age) in tags {
            origin.release(tag, &[("module.jai", &format!("x :: {};\n", tag.len()))]);
            forge.release("someone/lib", tag, *age);
        }

        project.rewrite("https://github.com/someone/lib", &origin.url());
        Self {
            project,
            origin,
            forge,
        }
    }

    fn run(&self, args: &[&str]) -> Run {
        self.project
            .jacket_env(args, &[("JACKET_FORGE_API", &self.forge.base)])
    }
}

#[test]
fn a_named_version_that_is_too_new_is_refused_with_the_override_in_the_note() {
    let world = World::new(
        "min-release-age = \"3d\"\n",
        &[("v1.2.0", 10 * DAY), ("v1.3.0", 20 * HOUR)],
    );
    let run = world.run(&["dep", "add", "someone/lib@v1.3.0"]);

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(
        run.err
            .contains("error: lib v1.3.0 was published 20 hours ago; min-release-age is 3d"),
        "{}",
        run.err
    );
    assert!(
        run.err.contains(
            "note: to accept it, pass `--min-release-age 0`, which records this on its entry:"
        ) && run
            .err
            .contains("lib = { git = \"someone/lib\", tag = \"v1.3.0\", min-release-age = \"0\" }"),
        "{}",
        run.err
    );
    assert!(
        !world.project.dir.join("modules/lib").exists(),
        "nothing was fetched"
    );
    assert!(!world.project.toml().contains("[dependencies]"));
}

#[test]
fn a_range_skips_versions_that_are_too_new_and_a_waiver_accepts_one() {
    let world = World::new(
        "min-release-age = \"3d\"\n",
        &[("v1.2.0", 10 * DAY), ("v1.3.0", 20 * HOUR)],
    );
    let run = world.run(&["dep", "add", "someone/lib@^1.0"]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    assert!(run.out.contains("v1.2.0"), "{}", run.out);
    assert!(
        run.out
            .contains("held back  v1.3.0 . published 20 h ago, waits ")
            && run.out.contains("min-release-age 3d + up to 3d of jitter"),
        "{}",
        run.out
    );
    // Waiving the policy for this entry lets update take the newer one.
    let toml = world.project.toml().replace(
        "version = \"^1.0\"",
        "version = \"^1.0\", min-release-age = \"0\"",
    );

    std::fs::write(world.project.dir.join("jacket.toml"), toml).unwrap();
    let run = world.run(&["dep", "update", "lib"]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    assert!(run.out.contains("v1.3.0"), "{}", run.out);
}

#[test]
fn nothing_old_enough_is_an_error_naming_the_newest() {
    let world = World::new("min-release-age = \"3d\"\n", &[("v1.0.0", 5 * HOUR)]);
    let run = world.run(&["dep", "add", "someone/lib"]);

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(
        run.err.contains("lib v1.0.0 was published 5 hours ago"),
        "{}",
        run.err
    );
    assert!(run.err.contains("min-release-age = \"0\""), "{}", run.err);
}

#[test]
fn an_age_that_cannot_be_checked_is_an_error_with_the_same_note() {
    // A tag without a release, a host that keeps no times, and a commit pin all have no age.
    let world = World::new("min-release-age = \"3d\"\n", &[]);

    world.origin.release("v1.0.0", &[]);
    let run = world.run(&["dep", "add", "someone/lib@v1.0.0"]);

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(
        run.err.contains("lib v1.0.0's age can't be checked")
            && run.err.contains("no release for v1.0.0"),
        "{}",
        run.err
    );
    assert!(run.err.contains("min-release-age = \"0\""), "{}", run.err);

    let plain = Project::new("[resolver]\nmin-release-age = \"3d\"\n");
    let local = Origin::new(&plain.root, "local", &[("module.jai", "")]);

    local.release("v1.0.0", &[]);
    let run = plain.jacket(&["dep", "add", &format!("{}@v1.0.0", local.url())]);

    assert_eq!(run.code, 2);
    assert!(run.err.contains("age can't be checked"), "{}", run.err);

    // An address that names no forge is not a local path.
    let daemon = "git://example.invalid/lib";

    plain.rewrite(daemon, &local.url());
    let run = plain.jacket(&["dep", "add", &format!("{daemon}@v1.0.0")]);

    assert_eq!(run.code, 2);
    assert!(
        run.err
            .contains("`git://example.invalid/lib` keeps no release times jacket can read"),
        "{}",
        run.err
    );

    let rev = world.origin.commit("tip");
    let run = world.run(&["dep", "add", &format!("someone/lib@{}", &rev[..7])]);

    assert_eq!(run.code, 2);
    assert!(
        run.err.contains("age can't be checked") && run.err.contains("rev = "),
        "{}",
        run.err
    );
}

#[test]
fn with_the_policy_off_nothing_asks_a_forge() {
    let world = World::new("min-release-age = \"0\"\n", &[("v1.0.0", HOUR)]);
    let run = world.run(&["dep", "add", "someone/lib@v1.0.0"]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    assert!(world.forge.log().is_empty());
}

#[test]
fn times_are_cached_and_lists_are_asked_for_with_their_etag() {
    let world = World::new("min-release-age = \"1d\"\n", &[("v1.0.0", 5 * DAY)]);

    assert_eq!(world.run(&["dep", "add", "someone/lib"]).code, 0);
    assert_eq!(world.forge.log().len(), 1);
    // The same tag at the same commit: answered from the cache.
    world.forge.clear();
    assert_eq!(world.run(&["dep", "update", "lib"]).code, 0);
    assert!(world.forge.log().is_empty(), "{:?}", world.forge.log());
    // A new release: the list is fetched again, conditionally, and now differs.
    world
        .origin
        .release("v1.1.0", &[("module.jai", "x :: 11;\n")]);
    world.forge.release("someone/lib", "v1.1.0", 4 * DAY);
    world.forge.clear();
    assert_eq!(world.run(&["dep", "update", "lib"]).code, 0);
    let log = world.forge.log();

    assert_eq!(log.len(), 1);
    assert!(log[0].conditional && log[0].status == 200, "{log:?}");
    // The tag moves to a new commit: the time cached for the old one does not apply, so the
    // list is asked for again, conditionally, and has not changed.
    world.origin.commit("moved");
    world.origin.tag("v1.1.0");
    world.forge.clear();
    let run = world.run(&["dep", "add", "someone/lib@v1.1.0", "--name", "again"]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    let log = world.forge.log();

    assert!(
        log.len() == 1 && log[0].conditional && log[0].status == 304,
        "{log:?}"
    );
}

#[test]
fn a_rate_limit_is_reported_with_the_token_to_set() {
    let world = World::new("min-release-age = \"1d\"\n", &[("v1.0.0", 5 * DAY)]);

    world.forge.limit(true);
    let run = world.run(&["dep", "add", "someone/lib"]);

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(
        run.err.contains("rate limit") && run.err.contains("GITHUB_TOKEN"),
        "{}",
        run.err
    );
}

#[test]
fn tokens_go_only_to_their_own_forge() {
    let world = World::new("min-release-age = \"1d\"\n", &[("v1.0.0", 5 * DAY)]);
    let envs = [
        ("JACKET_FORGE_API", world.forge.base.as_str()),
        ("GITHUB_TOKEN", "gh-secret"),
        ("GITLAB_TOKEN", "gl-secret"),
    ];

    assert_eq!(
        world
            .project
            .jacket_env(&["dep", "add", "someone/lib"], &envs)
            .code,
        0
    );
    let log = world.forge.log();

    assert_eq!(
        log[0].authorization.as_deref(),
        Some("Bearer gh-secret"),
        "{log:?}"
    );
    assert_eq!(log[0].private_token, None);
    // GitLab and Codeberg repositories.
    world.forge.release("grp/sub/lib2", "v1.0.0", 5 * DAY);
    let second = Origin::new(&world.project.root, "lib2", &[("module.jai", "")]);

    second.release("v1.0.0", &[]);
    world
        .project
        .rewrite("https://gitlab.com/grp/sub/lib2", &second.url());
    world.forge.clear();
    assert_eq!(
        world
            .project
            .jacket_env(&["dep", "add", "gitlab.com/grp/sub/lib2"], &envs)
            .code,
        0
    );
    let log = world.forge.log();

    assert_eq!(
        log[0].private_token.as_deref(),
        Some("gl-secret"),
        "{log:?}"
    );
    assert_eq!(log[0].authorization, None);
    world.forge.release("me/lib3", "v1.0.0", 5 * DAY);
    let third = Origin::new(&world.project.root, "lib3", &[("module.jai", "")]);

    third.release("v1.0.0", &[]);
    world
        .project
        .rewrite("https://codeberg.org/me/lib3", &third.url());
    world.forge.clear();
    assert_eq!(
        world
            .project
            .jacket_env(&["dep", "add", "codeberg.org/me/lib3"], &envs)
            .code,
        0
    );
    let log = world.forge.log();

    assert!(
        log[0].authorization.is_none() && log[0].private_token.is_none(),
        "{log:?}"
    );
}

#[test]
fn update_asks_github_once_for_every_dependency() {
    let world = World::new(
        "min-release-age = \"1d\"\nrelease-age-jitter = \"0\"\n",
        &[("v1.0.0", 5 * DAY)],
    );
    let other = Origin::new(&world.project.root, "other", &[("module.jai", "")]);

    other.release("v1.0.0", &[]);
    world
        .project
        .rewrite("https://github.com/someone/other", &other.url());
    world.forge.release("someone/other", "v1.0.0", 5 * DAY);
    let envs = [
        ("JACKET_FORGE_API", world.forge.base.as_str()),
        ("GITHUB_TOKEN", "t"),
    ];

    assert_eq!(
        world
            .project
            .jacket_env(&["dep", "add", "someone/lib"], &envs)
            .code,
        0
    );
    assert_eq!(
        world
            .project
            .jacket_env(&["dep", "add", "someone/other"], &envs)
            .code,
        0
    );
    other.release("v1.1.0", &[("module.jai", "y :: 1;\n")]);
    world.forge.release("someone/other", "v1.1.0", 3 * DAY);
    world
        .origin
        .release("v1.1.0", &[("module.jai", "y :: 2;\n")]);
    world.forge.release("someone/lib", "v1.1.0", 3 * DAY);
    world.forge.clear();
    // With no cached lists, one GraphQL query answers for both repositories.
    std::fs::remove_dir_all(world.project.root.join("cache")).unwrap();
    let run = world.project.jacket_env(&["dep", "update"], &envs);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    let posts: Vec<_> = world
        .forge
        .log()
        .into_iter()
        .filter(|r| r.method == "POST")
        .collect();

    assert_eq!(posts.len(), 1, "{:?}\n{}", world.forge.log(), run.err);
    assert!(
        world
            .forge
            .log()
            .iter()
            .all(|r| r.path.starts_with("/graphql")),
        "{:?}",
        world.forge.log()
    );
    assert!(run.out.matches("v1.1.0").count() >= 2, "{}", run.out);
}

#[test]
fn the_first_add_writes_a_seed() {
    let world = World::new(
        "min-release-age = \"1d\"\nrelease-age-jitter = \"2d\"\n",
        &[("v1.0.0", 30 * DAY)],
    );
    let run = world.run(&["dep", "add", "someone/lib"]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    assert!(!run.err.contains("warning"), "{}", run.err);
    assert!(
        world.project.toml().contains("seed = \""),
        "{}",
        world.project.toml()
    );
}

#[test]
fn the_same_seed_gives_the_same_wait_and_another_seed_another() {
    // A release just past the floor is accepted or not depending on the seed alone.
    let age = DAY + 12 * HOUR;
    let mut verdicts = Vec::new();

    for seed in ["a", "b", "c", "d", "e", "f", "g", "h"] {
        let verdict = || {
            let world = World::new(
                &format!(
                    "min-release-age = \"1d\"\nrelease-age-jitter = \"2d\"\nseed = \"{seed}\"\n"
                ),
                &[("v1.0.0", age)],
            );
            world.run(&["dep", "add", "someone/lib@v1.0.0"])
        };
        let (first, again) = (verdict(), verdict());

        assert_eq!(first.code, again.code, "seed {seed} is stable");
        verdicts.push(first.code);
    }

    assert!(
        verdicts.contains(&0) && verdicts.contains(&2),
        "seeds differ: {verdicts:?}"
    );
}

#[test]
fn init_lists_adopted_versions_that_break_the_policy() {
    let world = World::new("min-release-age = \"3d\"\n", &[("v1.0.0", 10 * HOUR)]);

    dep_support::git(
        &world.project.dir,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            &world.origin.url(),
            "modules/lib",
        ],
    );
    dep_support::git(
        &world.project.dir.join("modules/lib"),
        &["checkout", "-q", "v1.0.0"],
    );
    // The remote is GitHub as far as `.gitmodules` says.
    dep_support::git(
        &world.project.dir,
        &[
            "config",
            "-f",
            ".gitmodules",
            "submodule.modules/lib.url",
            "https://github.com/someone/lib",
        ],
    );
    let run = world.run(&["dep", "init"]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    assert!(
        run.err.contains("lib v1.0.0 was published 10 hours ago")
            && run.err.contains("min-release-age = \"0\""),
        "{}{}",
        run.out,
        run.err
    );
    assert!(world.project.toml().contains("lib = {"));
}

#[test]
fn with_no_settings_a_version_must_be_two_weeks_old() {
    let world = World::new("", &[("v1.2.0", 30 * DAY), ("v1.3.0", 10 * DAY)]);
    let run = world.run(&["dep", "add", "someone/lib@v1.3.0"]);

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(
        run.err
            .contains("error: lib v1.3.0 was published 10 days ago; min-release-age is 2w"),
        "{}",
        run.err
    );
    let run = world.run(&["dep", "add", "someone/lib@v1.2.0"]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
}

#[test]
fn a_zero_resolver_age_turns_the_default_policy_off() {
    let world = World::new("min-release-age = \"0\"\n", &[("v1.3.0", HOUR)]);
    let run = world.run(&["dep", "add", "someone/lib@v1.3.0"]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
}

#[test]
fn a_zero_resolver_age_turns_the_policy_off_whatever_the_jitter() {
    let world = World::new(
        "min-release-age = \"0\"\nrelease-age-jitter = \"2d\"\n",
        &[("v1.3.0", HOUR)],
    );
    let run = world.run(&["dep", "add", "someone/lib@v1.3.0"]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    assert!(world.forge.log().is_empty(), "{:?}", world.forge.log());
}

#[test]
fn add_can_waive_the_policy_for_one_entry_with_a_flag() {
    // A commit has no release time, so under a policy it can only be added with a waiver.
    let world = World::new("min-release-age = \"3d\"\n", &[]);
    let refused = world.run(&["dep", "add", "someone/lib"]);

    assert_eq!(refused.code, 2, "{}{}", refused.out, refused.err);
    assert!(
        refused.err.contains("`--min-release-age 0`"),
        "the note names the flag: {}",
        refused.err
    );
    let run = world.run(&["dep", "add", "someone/lib", "--min-release-age", "0"]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    let toml = world.project.toml();

    assert!(
        toml.contains("lib = { git = \"someone/lib\", rev = ")
            && toml.contains("min-release-age = \"0\" }"),
        "{toml}"
    );
    assert!(
        toml.contains("min-release-age = \"3d\""),
        "the resolver keeps its policy: {toml}"
    );
}

#[test]
fn a_flag_that_is_not_an_age_is_refused_before_anything_is_fetched() {
    let world = World::new("min-release-age = \"3d\"\n", &[]);
    let run = world.run(&["dep", "add", "someone/lib", "--min-release-age", "soon"]);

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(!world.project.dir.join("modules/lib").exists());
}

#[test]
fn update_to_a_version_that_is_too_new_is_an_error_with_the_override_note() {
    let world = World::new(
        "min-release-age = \"3d\"\n",
        &[("v1.2.0", 10 * DAY), ("v1.3.0", 20 * HOUR)],
    );

    assert_eq!(world.run(&["dep", "add", "someone/lib@v1.2.0"]).code, 0);
    let run = world.run(&["dep", "update", "lib", "--to", "v1.3.0"]);

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(
        run.err
            .contains("error: lib v1.3.0 was published 20 hours ago; min-release-age is 3d")
            && run.err.contains("`--min-release-age 0`")
            && run.err.contains("min-release-age = \"0\" }"),
        "{}",
        run.err
    );
    let run = world.run(&[
        "dep",
        "update",
        "lib",
        "--to",
        "v1.3.0",
        "--min-release-age",
        "0",
    ]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    assert!(run.out.contains("v1.3.0"), "{}", run.out);
    let toml = world.project.toml();

    assert!(
        toml.contains("lib = { git = \"someone/lib\", tag = \"v1.3.0\", min-release-age = \"0\" }"),
        "{toml}"
    );
}

#[test]
fn the_first_add_computes_the_wait_with_the_seed_it_writes() {
    // The figure in the first add's note is the one every later command shows.
    let world = World::new(
        "min-release-age = \"3d\"\nrelease-age-jitter = \"2d\"\n",
        &[("v1.0.0", 30 * DAY), ("v1.1.0", 2 * DAY)],
    );
    let wait = |out: &str| {
        let at = out.find(", waits ").expect(out);

        out[at..].lines().next().unwrap().to_string()
    };
    let first = world.run(&["dep", "add", "someone/lib@^1.0"]);

    assert_eq!(first.code, 0, "{}{}", first.out, first.err);
    assert!(world.project.toml().contains("seed = \""));
    let later = world.run(&["dep", "update", "lib"]);

    assert_eq!(later.code, 0, "{}{}", later.out, later.err);
    assert_eq!(wait(&first.out), wait(&later.out));
}

#[test]
fn update_with_the_flag_records_it_on_a_dependency_that_stays_put() {
    let world = World::new("min-release-age = \"3d\"\n", &[("v1.2.0", 10 * DAY)]);

    assert_eq!(world.run(&["dep", "add", "someone/lib@^1.0"]).code, 0);
    let before = world.project.commit_count();
    let run = world.run(&["dep", "update", "lib", "--min-release-age", "5d"]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    assert!(
        run.out.contains("up to date") && run.out.contains("recorded min-release-age = 5d"),
        "{}",
        run.out
    );
    assert!(
        world
            .project
            .toml()
            .contains("version = \"^1.0\", min-release-age = \"5d\""),
        "{}",
        world.project.toml()
    );
    assert_eq!(world.project.commit_count(), before, "nothing is committed");
    // The same value again changes nothing.
    let again = world.run(&["dep", "update", "lib", "--min-release-age", "5d"]);

    assert!(!again.out.contains("recorded"), "{}", again.out);
}

#[test]
fn a_first_add_refused_for_its_age_keeps_the_seed_its_wait_was_worked_out_with() {
    let world = World::new(
        "min-release-age = \"3d\"\nrelease-age-jitter = \"2d\"\n",
        &[("v1.0.0", 2 * DAY)],
    );
    let wait = |err: &str| {
        let at = err.find("this version waits ").expect(err);

        err[at..].split(')').next().unwrap().to_string()
    };
    let first = world.run(&["dep", "add", "someone/lib@^1.0"]);

    assert_eq!(first.code, 2, "{}{}", first.out, first.err);
    let toml = world.project.toml();

    assert!(
        toml.contains("seed = \"") && !toml.contains("[dependencies]"),
        "only the seed is kept: {toml}"
    );
    let second = world.run(&["dep", "add", "someone/lib@^1.0"]);

    assert_eq!(wait(&first.err), wait(&second.err));
}

/// A flag stricter than the pinned version's age leaves no version to move to: the pin stays,
/// and the flag is still recorded.
#[test]
fn update_with_the_flag_records_it_when_every_version_is_too_new_and_the_pin_stays() {
    let world = World::new("min-release-age = \"3d\"\n", &[("v1.2.0", 10 * DAY)]);
    let add = world.run(&["dep", "add", "someone/lib@^1.0"]);

    assert_eq!(add.code, 0, "{}{}", add.out, add.err);
    let run = world.run(&["dep", "update", "lib", "--min-release-age", "30d"]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    assert!(
        run.out.contains("recorded min-release-age = 30d"),
        "{}{}",
        run.out,
        run.err
    );
    let toml = world.project.toml();

    assert!(
        toml.contains("version = \"^1.0\", min-release-age = \"30d\""),
        "{toml}"
    );
}

/// What `add` prints under the policy: the summary of `jacket build`, the held-back release as
/// a muted row, and nothing on standard error.
#[test]
fn add_prints_a_summary_with_the_held_back_release_as_a_row() {
    let world = World::new(
        "min-release-age = \"3d\"\nrelease-age-jitter = \"0\"\n",
        &[("v1.2.0", 10 * DAY), ("v1.3.0", 20 * HOUR)],
    );
    let run = world.run(&["dep", "add", "someone/lib"]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    assert_eq!(run.err, "");
    let lines: Vec<&str> = run.out.lines().collect();

    assert_eq!(lines.len(), 6, "{}", run.out);
    assert_eq!(lines[0], "> lib  someone/lib");
    assert_eq!(lines[1], "  version    v1.2.0  ^1.2.0");
    assert!(lines[2].starts_with("  commit     "), "{}", run.out);
    assert_eq!(lines[3], "  path       modules/lib");
    assert_eq!(
        lines[4],
        "  held back  v1.3.0 . published 20 h ago, min-release-age 3d"
    );
    assert_eq!(lines[5], "+ added lib");
}

#[test]
fn list_is_a_muted_header_over_aligned_rows() {
    let world = World::new(
        "min-release-age = \"3d\"\nrelease-age-jitter = \"0\"\n",
        &[("v1.2.0", 10 * DAY), ("v1.3.0", 20 * HOUR)],
    );

    assert_eq!(world.run(&["dep", "add", "someone/lib"]).code, 0);
    let run = world.run(&["dep", "list"]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    let lines: Vec<&str> = run.out.lines().collect();

    assert_eq!(lines.len(), 4, "{}", run.out);
    assert_eq!(lines[0], "> dependencies  1 dependency");
    assert_eq!(
        lines[1],
        "  name  asked   resolved  commit   path         newer"
    );
    assert!(
        lines[2].starts_with("  lib   ^1.2.0  v1.2.0    ")
            && lines[2].ends_with("  modules/lib  v1.3.0 held back"),
        "{}",
        run.out
    );
    assert_eq!(lines[3], "+ 1 dependency checked out");
}

/// Colour and glyphs follow the rule of the build summary: `FORCE_COLOR` paints, and
/// `JAIC_DIAGNOSTICS=unicode` spells `❯ ✓ ·`.
#[test]
fn the_summary_is_painted_and_spelled_as_the_build_summary_is() {
    let world = World::new(
        "min-release-age = \"3d\"\nrelease-age-jitter = \"0\"\n",
        &[("v1.2.0", 10 * DAY), ("v1.3.0", 20 * HOUR)],
    );
    let envs = [
        ("JACKET_FORGE_API", world.forge.base.as_str()),
        ("FORCE_COLOR", "1"),
        ("JAIC_DIAGNOSTICS", "unicode"),
    ];
    let run = world
        .project
        .jacket_env(&["dep", "add", "someone/lib"], &envs);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    let lines: Vec<&str> = run.out.lines().collect();

    assert_eq!(lines[0], "\x1b[1m❯ lib\x1b[0m  \x1b[2msomeone/lib\x1b[0m");
    assert!(
        lines[4].contains("\x1b[33mv1.3.0\x1b[0m \x1b[2m·\x1b[0m \x1b[2mpublished 20 h ago"),
        "{}",
        run.out
    );
    assert_eq!(lines[5], "\x1b[32m✓\x1b[0m added lib");
    let refused = world.project.jacket_env(
        &["dep", "add", "someone/lib@v1.3.0", "--name", "again"],
        &envs,
    );

    assert_eq!(refused.code, 2, "{}{}", refused.out, refused.err);
    assert!(
        refused
            .err
            .starts_with("\x1b[1;31merror:\x1b[0m again v1.3.0 was published 20 hours ago"),
        "{}",
        refused.err
    );
    assert!(
        refused.err.contains("\x1b[1;36mnote:\x1b[0m to accept it"),
        "{}",
        refused.err
    );
}
