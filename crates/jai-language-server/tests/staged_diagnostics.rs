//! An edit publishes the compiler's diagnostics first and the lints after them, without losing
//! or reordering any. The interrupt state is process-wide, so every test takes `LOCK`.

use jai_language_server::{Diagnostic, DiagnosticCode, DocumentUri, Session, Stage};
use test_support::lsp::{session, uri};

use crate::LOCK;

const SOURCE: &str = "#import \"Basic\";\nmain :: () {\n    xs: [..] int;\n    array_add(*xs, 1);\n    p := *xs[0];\n    array_add(*xs, 2);\n    print(\"%\\n\", p.*);\n    return;\n    never := 1;\n}\n";

fn open() -> Session {
    let mut s = session();

    s.open(
        DocumentUri::parse("file:///lsp-test/jacket.toml").unwrap(),
        1,
        "[lint.rules]\npointer_lifetime = \"warn\"\n".into(),
    )
    .unwrap();
    s.open(uri(), 1, SOURCE.into()).unwrap();
    s
}

/// A finding of the lint pass: a rule `jailint` owns. The rules `jaic` owns are published with
/// the compile stage, as soon as the compile is in.
fn is_lint(d: &Diagnostic) -> bool {
    matches!(d.code, DiagnosticCode::Rule(rule) if rule.owner == jaic::lints::Owner::Jailint)
}

fn of_source(all: Vec<(String, i32, Vec<Diagnostic>)>) -> Vec<Diagnostic> {
    all.into_iter()
        .find(|(u, ..)| u == uri().as_str())
        .expect("the document is published")
        .2
}

#[test]
fn the_compile_stage_carries_no_lints_and_the_full_stage_all_of_them() {
    let _guard = LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    jaic::interrupt::request(false);
    let s = open();
    let first = of_source(s.staged_unless_interrupted(Stage::Compile).unwrap());

    assert!(
        first
            .iter()
            .any(|d| d.code == DiagnosticCode::rule("unreachable_statements")),
        "{first:?}"
    );
    assert!(!first.iter().any(is_lint), "{first:?}");
    let full = of_source(s.staged_unless_interrupted(Stage::Full).unwrap());

    assert!(full.iter().any(is_lint), "{full:?}");
    // Nothing the first stage published is gone, and the order is the one a full check has.
    let kept: Vec<_> = full.iter().filter(|d| !is_lint(d)).cloned().collect();

    assert_eq!(format!("{kept:?}"), format!("{first:?}"));
    assert_eq!(
        format!("{full:?}"),
        format!("{:?}", of_source(s.publications()))
    );
}

/// After an edit, the compile stage shows the lints of the last full check where they are now,
/// so they are not cleared and drawn again; the full stage then has the lints of the new text.
#[test]
fn the_compile_stage_after_an_edit_carries_the_last_lints_moved() {
    let _guard = LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    jaic::interrupt::request(false);
    let mut s = open();
    let full = of_source(s.staged_unless_interrupted(Stage::Full).unwrap());
    let lints: Vec<_> = full.into_iter().filter(is_lint).collect();

    assert!(!lints.is_empty());
    let edit = jai_language_server::TextChange {
        range: None,
        range_length: None,
        text: format!("\n{SOURCE}"),
    };

    s.change(&uri(), 2, &[edit]).unwrap();
    let first = of_source(s.staged_unless_interrupted(Stage::Compile).unwrap());
    let carried: Vec<_> = first.into_iter().filter(is_lint).collect();

    assert_eq!(carried.len(), lints.len(), "{carried:?}");

    for (now, before) in carried.iter().zip(&lints) {
        assert_eq!(now.message, before.message);
        assert_eq!(now.range.start.line, before.range.start.line + 1);
    }

    let full = of_source(s.staged_unless_interrupted(Stage::Full).unwrap());
    let found: Vec<_> = full.into_iter().filter(is_lint).collect();

    assert_eq!(format!("{found:?}"), format!("{carried:?}"));
}

/// The rules `jaic` owns read only what the compile recorded, so the compile stage publishes
/// them without waiting for the lint pass.
#[test]
fn the_compile_stage_publishes_the_rules_jaic_owns() {
    let _guard = LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    jaic::interrupt::request(false);
    let mut s = session();

    s.open(uri(), 1, "main :: () {\n    spare := 4;\n}\n".into())
        .unwrap();
    let first = of_source(s.staged_unless_interrupted(Stage::Compile).unwrap());

    assert!(
        first
            .iter()
            .any(|d| d.code == DiagnosticCode::rule("unused_variable")),
        "{first:?}"
    );
}

/// A stale suppression of a rule only `jailint` runs is judged by the full stage; the compile
/// stage after an edit keeps it where it was, and judges the names of the rules `jaic` owns.
#[test]
fn the_compile_stage_judges_the_suppressions_of_the_rules_jaic_owns() {
    let _guard = LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    jaic::interrupt::request(false);
    let mut s = session();

    s.open(
        uri(),
        1,
        "#import \"Basic\";\nmain :: () {\n    // jailint: allow(unused_variable)\n    x := 1;\n    print(\"%\", x);\n}\n"
            .into(),
    )
    .unwrap();
    let first = of_source(s.staged_unless_interrupted(Stage::Compile).unwrap());

    assert!(
        first
            .iter()
            .any(|d| d.code == DiagnosticCode::rule("unused_suppression")),
        "{first:?}"
    );
}

fn unused_variables(all: &[Diagnostic]) -> usize {
    all.iter()
        .filter(|d| d.code == DiagnosticCode::rule("unused_variable"))
        .count()
}

fn replace_all(s: &mut Session, version: i32, text: &str) {
    let edit = jai_language_server::TextChange {
        range: None,
        range_length: None,
        text: text.into(),
    };

    s.change(&uri(), version, &[edit]).unwrap();
}

/// What names a variable is part of the text, not of a past check: taking the only use away
/// reports the variable again, and putting it back clears the finding, at both stages.
#[test]
fn unused_variable_findings_follow_the_edits() {
    let _guard = LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    jaic::interrupt::request(false);
    let mut s = session();
    let used = "#import \"Basic\";\nmain :: () {\n    n := 4;\n    print(\"%\\n\", n);\n}\n";
    let unused = "#import \"Basic\";\nmain :: () {\n    n := 4;\n}\n";

    s.open(uri(), 1, used.into()).unwrap();
    let full = of_source(s.staged_unless_interrupted(Stage::Full).unwrap());

    assert_eq!(unused_variables(&full), 0, "{full:?}");

    for (version, text, expected) in [(2, unused, 1), (3, used, 0), (4, unused, 1), (5, used, 0)] {
        replace_all(&mut s, version, text);
        let first = of_source(s.staged_unless_interrupted(Stage::Compile).unwrap());

        assert_eq!(
            unused_variables(&first),
            expected,
            "compile, v{version}: {first:?}"
        );
        let full = of_source(s.staged_unless_interrupted(Stage::Full).unwrap());

        assert_eq!(
            unused_variables(&full),
            expected,
            "full, v{version}: {full:?}"
        );
    }
}

/// A variable used only by a procedure that is edited stays reported once the use goes, though
/// the body that used it was checked before.
#[test]
fn a_use_taken_back_by_editing_its_body_is_taken_back() {
    let _guard = LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    jaic::interrupt::request(false);
    let mut s = session();
    let before = "#import \"Basic\";\nmain :: () {\n    n := 4;\n    show :: () { print(\"%\\n\", 1); }\n    show();\n    print(\"%\\n\", n);\n}\n";
    let after = "#import \"Basic\";\nmain :: () {\n    n := 4;\n    show :: () { print(\"%\\n\", 1); }\n    show();\n}\n";

    s.open(uri(), 1, before.into()).unwrap();
    let full = of_source(s.staged_unless_interrupted(Stage::Full).unwrap());

    assert_eq!(unused_variables(&full), 0, "{full:?}");
    replace_all(&mut s, 2, after);
    let full = of_source(s.staged_unless_interrupted(Stage::Full).unwrap());

    assert_eq!(unused_variables(&full), 1, "{full:?}");
}
