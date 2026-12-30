//! What the lifetime rules conclude where branches and loops join.
use super::*;

#[test]
fn lifetime_loop_declarations_clear_old_header_aliases_without_extending_borrows() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/loop-locals.jai");
    let (findings, text) = lint_with(
        &path,
        &[("returned_local_address", Level::Warn)],
        Config {
            lifetime_mode: Some(jacket_config::LifetimeMode::Strict),
            ..Config::default()
        },
    );

    assert_eq!(findings.len(), 1, "{}", rendered(&findings, &text, &path));
    assert!(findings[0].start > text.find("bad ::").unwrap());
}

#[test]
fn lifetime_branch_feasibility_preserves_only_possible_releases() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/feasible-branches.jai");
    let (lints, text) = lint_with(
        &path,
        &[("use_after_free", Level::Warn)],
        Config {
            lifetime_mode: Some(jacket_config::LifetimeMode::Strict),
            ..Config::default()
        },
    );

    assert_eq!(lints.len(), 2, "{}", rendered(&lints, &text, &path));
    assert!(
        lints
            .iter()
            .all(|l| l.start > text.find("changed_condition").unwrap())
    );
}

#[test]
fn lifetime_array_capacity_separates_possible_from_required_growth() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/array-capacity.jai");
    let levels = [("pointer_lifetime", Level::Warn)];
    let (must, text) = lint(&path, &levels);

    assert_eq!(must.len(), 1, "{}", rendered(&must, &text, &path));
    assert!(must[0].start > text.find("count_changed").unwrap());
    let (strict, text) = lint_with(
        &path,
        &levels,
        Config {
            lifetime_mode: Some(jacket_config::LifetimeMode::Strict),
            ..Config::default()
        },
    );

    assert_eq!(strict.len(), 3, "{}", rendered(&strict, &text, &path));
}

/// The one strict `use_after_free` of `name`, which shows the condition its only bad path takes.
fn assert_strict_path(name: &str) {
    let path = repo().join("tests/lint/pointer_lifetime/strict").join(name);
    let (lints, text) = lint_with(
        &path,
        &[("use_after_free", Level::Warn)],
        Config {
            lifetime_mode: Some(jacket_config::LifetimeMode::Strict),
            ..Config::default()
        },
    );

    assert_eq!(lints.len(), 1, "{}", rendered(&lints, &text, &path));
    assert!(
        lints[0].message.contains("(0 other bad paths)"),
        "{}",
        lints[0].message
    );
    assert!(
        lints[0]
            .secondary
            .iter()
            .any(|l| l.message.contains("takes this condition as true")),
        "{}",
        rendered(&lints, &text, &path)
    );
}

#[test]
fn lifetime_strict_path_goes_past_a_write_to_other_storage() {
    assert_strict_path("path-past-write.jai");
}

#[test]
fn lifetime_strict_path_follows_a_release_that_is_only_possible() {
    assert_strict_path("path-possible-release.jai");
}

#[test]
fn lifetime_strict_possible_release_ends_what_a_place_held_before_the_call_wrote_it() {
    assert_strict_path("path-release-then-write.jai");
}
