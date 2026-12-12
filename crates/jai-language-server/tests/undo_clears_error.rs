//! Putting back the text an error was typed over publishes the error away, however soon after
//! the edit it is done.

use jai_language_server::{Diagnostic, DiagnosticSeverity, Session, Stage, TextChange};
use test_support::lsp::{session, uri};

use crate::LOCK;

const CLEAN: &str = "live :: (value: int) -> int {\n    return value;\n}\n";
const BROKEN: &str = "live :: (value: int) -> int {\n    return valu;\n}\n";

fn replace(s: &mut Session, version: i32, text: &str) {
    let edit = TextChange {
        range: None,
        range_length: None,
        text: text.into(),
    };

    s.change(&uri(), version, &[edit]).unwrap();
}

fn errors(s: &Session, stage: Stage) -> Vec<Diagnostic> {
    s.staged_unless_interrupted(stage)
        .expect("not interrupted")
        .into_iter()
        .find(|(u, ..)| u == uri().as_str())
        .expect("the document is published")
        .2
        .into_iter()
        .filter(|d| d.severity == DiagnosticSeverity::Error)
        .collect()
}

#[test]
fn an_undo_after_a_published_error_publishes_it_away() {
    let _guard = LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    jaic::interrupt::request(false);
    let mut s = session();

    s.open(uri(), 1, CLEAN.into()).unwrap();
    assert!(errors(&s, Stage::Full).is_empty());
    replace(&mut s, 2, BROKEN);
    assert!(!errors(&s, Stage::Compile).is_empty());
    replace(&mut s, 3, CLEAN);
    assert!(errors(&s, Stage::Compile).is_empty());
    assert!(errors(&s, Stage::Full).is_empty());
}

#[test]
fn an_undo_before_the_error_was_published_publishes_the_clean_state() {
    let _guard = LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    jaic::interrupt::request(false);
    let mut s = session();

    s.open(uri(), 1, CLEAN.into()).unwrap();
    assert!(errors(&s, Stage::Full).is_empty());
    replace(&mut s, 2, BROKEN);
    replace(&mut s, 3, CLEAN);
    assert!(errors(&s, Stage::Compile).is_empty());
    assert!(errors(&s, Stage::Full).is_empty());
}

/// A body typed into a syntax error is replaced in the kept compile from the parse made of the
/// text beforehand, and publishes what opening that text publishes.
#[test]
fn a_body_edited_into_a_syntax_error_publishes_what_a_fresh_open_does() {
    const BEFORE: &str = "helper :: (a: int) -> int {\n    return a + 1;\n}\n\nmain :: () {\n    x := helper(1);\n    y := x + 2;\n}\n";
    const AFTER: &str = "helper :: (a: int) -> int {\n    return a + 1;\n}\n\nmain :: () {\n    x := helper(1);\n    y := x + ;\n    z := missing;\n    helper(\n}\n";

    let _guard = LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    jaic::interrupt::request(false);
    let mut edited = session();

    edited.open(uri(), 1, BEFORE.into()).unwrap();
    assert!(errors(&edited, Stage::Full).is_empty());
    replace(&mut edited, 2, AFTER);
    let after_edit = errors(&edited, Stage::Full);
    let mut fresh = session();

    fresh.open(uri(), 2, AFTER.into()).unwrap();

    assert!(!after_edit.is_empty());
    assert_eq!(
        format!("{after_edit:?}"),
        format!("{:?}", errors(&fresh, Stage::Full))
    );
}
