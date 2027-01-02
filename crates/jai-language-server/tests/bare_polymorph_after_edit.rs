//! An edit that leaves a polymorphic procedure named without arguments reports it, as a fresh
//! session does: the error belongs to the procedure that failed, not to the edited text.
use test_support::lsp::server::{Setup, edited_like_fresh};

fn edited_answers_like_fresh(before: &str, after: &str) {
    let messages = edited_like_fresh(Setup::stdlib, before, after, |server, main| {
        let found = server.diagnostics(main);

        found.into_iter().map(|d| d.message).collect::<Vec<_>>()
    });

    assert!(!messages.is_empty(), "nothing is reported for:\n{after}");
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
