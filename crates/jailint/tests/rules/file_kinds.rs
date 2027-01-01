//! Which rules read generated files and macro bodies.
use jaic::lints::Category;

use super::*;

#[test]
fn generated_files_are_skipped_by_unused_rules() {
    let file = repo().join("tests/lint/unused_import/generated.jai");
    let levels: Vec<(&str, Level)> = [
        "unused_import",
        "unused_parameter",
        "unused_variable",
        "unused_result",
    ]
    .into_iter()
    .map(|r| (r, Level::Warn))
    .collect();
    let (lints, text) = lint(&file, &levels);

    assert!(lints.is_empty(), "{}", rendered(&lints, &text, &file));
}

#[test]
fn files_generated_with_a_tool_are_skipped_by_enum_member_prefix() {
    let file = repo().join("tests/lint/enum_member_prefix/generated.jai");
    let (lints, text) = lint(&file, &[("enum_member_prefix", Level::Warn)]);

    assert!(lints.is_empty(), "{}", rendered(&lints, &text, &file));
}

#[test]
fn generated_files_skip_pedantic_rules_and_keep_correctness_rules() {
    let file = repo().join("tests/lint/float_equality/generated.jai");
    let levels = [
        ("float_equality", Level::Warn),
        ("reversed_range", Level::Warn),
    ];
    let (lints, text) = lint(&file, &levels);
    let rules: Vec<&str> = lints.iter().map(|l| l.rule).collect();

    assert_eq!(
        rules,
        ["reversed_range"],
        "{}",
        rendered(&lints, &text, &file)
    );
}

#[test]
fn a_generated_file_gets_no_style_pedantic_or_restriction_finding() {
    let file = repo().join("tests/lint/exit_in_module/generated.jai");
    let levels: Vec<(&str, Level)> = jailint::RULES
        .iter()
        .filter(|r| {
            matches!(
                r.category(),
                Category::Style | Category::Pedantic | Category::Restriction
            )
        })
        .map(|r| (r.name, Level::Warn))
        .collect();
    let (lints, text) = lint(&file, &levels);

    assert!(lints.is_empty(), "{}", rendered(&lints, &text, &file));
}

#[test]
fn rules_about_spelling_read_macro_bodies() {
    let file = repo().join("tests/lint/mixed_case_hex_literals/macro.jai");
    let levels = [
        ("assert_constant", Level::Warn),
        ("mixed_case_hex_literals", Level::Warn),
        ("unnecessary_semicolon", Level::Warn),
    ];
    let (lints, text) = lint(&file, &levels);
    let rules: Vec<&str> = lints.iter().map(|l| l.rule).collect();

    assert_eq!(
        rules,
        [
            "assert_constant",
            "mixed_case_hex_literals",
            "unnecessary_semicolon"
        ],
        "{}",
        rendered(&lints, &text, &file)
    );
}
