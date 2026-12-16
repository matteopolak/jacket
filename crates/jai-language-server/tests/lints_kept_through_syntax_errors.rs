//! A statement typed half-way breaks the file's syntax, and a file that does not parse has no
//! lints. The lints already shown stay (moved to where they are) until the text parses again,
//! instead of vanishing for the length of the typing and being drawn anew. The interrupt state
//! is process-wide, so every test takes `LOCK`.

use jai_language_server::{Diagnostic, DiagnosticCode, DocumentUri, Session, Stage, TextChange};
use test_support::lsp::{session, uri};

use crate::LOCK;

const SOURCE: &str = "#import \"Basic\";\nmain :: () {\n    xs: [..] int;\n    array_add(*xs, 1);\n    p := *xs[0];\n    array_add(*xs, 2);\n    print(\"%\\n\", p.*);\n    return;\n}\n";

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

fn lints(s: &Session) -> Vec<Diagnostic> {
    s.staged_unless_interrupted(Stage::Live)
        .unwrap()
        .into_iter()
        .find(|(u, ..)| u == uri().as_str())
        .expect("the document is published")
        .2
        .into_iter()
        .filter(|d| matches!(d.code, DiagnosticCode::Lint(_)))
        .collect()
}

fn insert(s: &mut Session, version: i32, text: &str) {
    let at = SOURCE.find("    return;").unwrap();
    let edit = TextChange {
        range: None,
        range_length: None,
        text: format!("{}{text}{}", &SOURCE[..at], &SOURCE[at..]),
    };

    s.change(&uri(), version, &[edit]).unwrap();
}

#[test]
fn lints_stay_while_a_statement_is_half_typed() {
    let _guard = LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    jaic::interrupt::request(false);
    let mut s = open();
    let before = lints(&s);

    assert!(!before.is_empty());
    // `y := (` does not parse: the lints of this text are none, the ones shown stay.
    insert(&mut s, 2, "    y := (\n");

    let during = lints(&s);

    assert_eq!(format!("{during:?}"), format!("{before:?}"));

    // What a check of the whole text answers is not shown differently: it has none.
    let checked = s.publications();

    assert!(
        !checked
            .iter()
            .flat_map(|(_, _, all)| all)
            .any(|d| matches!(d.code, DiagnosticCode::Lint(_)))
    );

    // Parsing again, the lints are those of the new text, as a server that never saw the
    // broken one finds them.
    insert(&mut s, 3, "    y := 3;\n");

    let after = lints(&s);
    let mut cold = session();

    cold.open(
        DocumentUri::parse("file:///lsp-test/jacket.toml").unwrap(),
        1,
        "[lint.rules]\npointer_lifetime = \"warn\"\n".into(),
    )
    .unwrap();
    let at = SOURCE.find("    return;").unwrap();

    cold.open(
        uri(),
        1,
        format!("{}    y := 3;\n{}", &SOURCE[..at], &SOURCE[at..]),
    )
    .unwrap();

    assert_eq!(format!("{after:?}"), format!("{:?}", lints(&cold)));
}
