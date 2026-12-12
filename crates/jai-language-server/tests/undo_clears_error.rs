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
