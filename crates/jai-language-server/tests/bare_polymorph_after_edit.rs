//! An edit that leaves a polymorphic procedure named without arguments reports it, as a fresh
//! session does: the error belongs to the procedure that failed, not to the edited text.
use jai_language_server::{DocumentUri, Session, TextChange};
use test_support::lsp::{session, uri};

fn messages(session: &Session, uri: &DocumentUri) -> Vec<String> {
    let found = session.diagnostics(uri).unwrap();

    found.into_iter().map(|d| d.message).collect()
}

fn edited_answers_like_fresh(before: &str, after: &str) {
    let mut edited = session();

    edited.open(uri(), 1, before.into()).unwrap();
    let _ = messages(&edited, &uri());
    let whole = TextChange {
        range: None,
        range_length: None,
        text: after.into(),
    };

    edited.change(&uri(), 2, &[whole]).unwrap();

    let mut fresh = session();

    fresh.open(uri(), 1, after.into()).unwrap();

    let expected = messages(&fresh, &uri());

    assert!(!expected.is_empty());
    assert_eq!(messages(&edited, &uri()), expected, "{after}");
}

#[test]
fn a_body_edit_reports_it() {
    let program =
        |value: &str| format!("f :: (x: $T) {{}}\nmain :: () {{\n    n := {value};\n}}\n");

    edited_answers_like_fresh(&program("f(1)"), &program("f"));
}

#[test]
fn a_declaration_edit_reports_it() {
    let program = |value: &str| {
        format!("f :: (x: $T) -> int {{ return 1; }}\nN := {value};\nmain :: () {{}}\n")
    };

    edited_answers_like_fresh(&program("f(1)"), &program("f"));
}
