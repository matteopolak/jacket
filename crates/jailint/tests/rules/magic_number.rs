use super::*;

/// The text each `magic_number` finding of the fixture `name` covers.
fn magic_numbers(name: &str, config: Config) -> Vec<String> {
    let file = repo().join("tests/lint/magic_number").join(name);
    let (lints, text) = lint_with(&file, &[("magic_number", Level::Warn)], config);

    lints
        .iter()
        .map(|l| text[l.start..l.end].to_string())
        .collect()
}

#[test]
fn magic_number_skips_the_body_of_a_test_unless_asked() {
    let in_tests = Config {
        magic_number_in_tests: Some(true),
        ..Config::default()
    };

    assert_eq!(
        magic_numbers("in_test.jai", Config::default()),
        ["41", "8650"]
    );
    assert_eq!(
        magic_numbers("in_test.jai", in_tests),
        ["37", "8640", "41", "8650"]
    );
}

#[test]
fn magic_number_settings() {
    let found = |config: Config| magic_numbers("bad.jai", config);

    let all = found(Config::default());
    let all_with_tests = found(Config {
        magic_number_in_tests: Some(true),
        ..Config::default()
    });

    assert_eq!(all, all_with_tests);
    assert_eq!(
        all,
        [
            "37", "8640", "45", "1.37", "-13", "3600", "0.3", "47", "97", "34", "92", "9", "65",
            "88"
        ]
    );
    // An allowed number is allowed negated too; whole numbers below the minimum pass.
    let tuned = found(Config {
        magic_number_in_tests: Some(true),
        magic_number_allow: vec![13.0, 1.37, 3600.0],
        magic_number_min: Some(50.0),
        ..Config::default()
    });

    assert_eq!(tuned, ["8640", "0.3", "97", "92", "65", "88"]);
}
