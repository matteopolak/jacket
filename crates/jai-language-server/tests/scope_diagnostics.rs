//! Errors of a `Scope` lookup in a macro body, raised by the expansions at its call sites.
use jai_language_server::{
    Diagnostic, DiagnosticSeverity, DocumentUri, Position, Range, Session, TextChange,
};
use test_support::lsp::{session, uri};

const MACRO: &str = "#import \"Basic\";\nreport :: (caller := #scope_caller) #expand {\n    print(\"depth % in %\\n\", caller.depth, caller.hey);\n}\n";
const FIRST: &str = "first_level :: () {\n    depth := 1;\n    report();\n}\n";
const SECOND: &str = "second_level :: () {\n    depth := 2;\n    hey := 6;\n    report();\n}\n";
const MAIN: &str = "main :: () { first_level(); second_level(); }\n";

fn text() -> String {
    format!("{MACRO}{FIRST}{SECOND}{MAIN}")
}

fn opened(text: &str) -> (Session, DocumentUri) {
    let mut session = session();
    let uri = uri();

    session.open(uri.clone(), 1, text.into()).unwrap();
    (session, uri)
}

fn published(session: &Session, uri: &DocumentUri) -> Vec<Diagnostic> {
    session.diagnostics(uri).unwrap()
}

fn summary(diagnostics: &[Diagnostic]) -> Vec<(Range, DiagnosticSeverity, String)> {
    let mut all: Vec<_> = diagnostics
        .iter()
        .map(|d| (d.range, d.severity, d.message.clone()))
        .collect();

    all.sort_by_key(|(r, s, m)| (r.start.line, r.start.character, *s as u8, m.clone()));
    all
}

#[test]
fn removing_the_call_that_raised_an_error_removes_it() {
    let (mut session, uri) = opened(&text());
    let before = published(&session, &uri);

    assert!(
        before
            .iter()
            .any(|d| d.message.contains("`hey` is not declared")),
        "{before:?}"
    );

    let at = text().find("    report();\n}\nsecond_level").unwrap();
    let line = text()[..at].lines().count() as u32;

    session
        .change(
            &uri,
            2,
            &[TextChange {
                range: Some(Range {
                    start: Position {
                        line,
                        character: 4,
                    },
                    end: Position {
                        line,
                        character: 4,
                    },
                }),
                range_length: None,
                text: "// ".into(),
            }],
        )
        .unwrap();
    let edited = published(&session, &uri);
    let (fresh, fresh_uri) = opened(session.document_text(&uri).unwrap());

    assert_eq!(summary(&edited), summary(&published(&fresh, &fresh_uri)));
}

#[test]
fn one_problem_is_one_diagnostic_at_the_use() {
    let (session, uri) = opened(&text());
    let found = published(&session, &uri);

    let errors: Vec<_> = found
        .iter()
        .filter(|d| d.message.contains("`hey` is not declared"))
        .collect();

    assert_eq!(errors.len(), 1, "{found:?}");
    let at = errors[0].range;

    // At the call that expands the macro, with the place in the body as its note.
    assert_eq!(at.start.line, 6, "{found:?}");
    assert_eq!(errors[0].related[0].range.start.line, 2, "{found:?}");

    assert_eq!(
        found.iter().filter(|d| d.range == at).count(),
        1,
        "{found:?}"
    );
}
