//! Parameters of procedures without a body (`#intrinsic`, `#foreign`).

use jai_language_server::{Position, SemanticTokenKind, Session};
use test_support::lsp::{at_nth, session, uri};

fn hover(s: &Session, position: Position) -> String {
    s.hover(&uri(), position)
        .unwrap()
        .expect("hover")
        .contents
        .value
}

#[test]
fn semantic_tokens_read_a_parameter_of_a_procedure_without_a_body_as_one() {
    let text = "cas :: (pointer: *$T, old: T) -> (success: bool) #intrinsic;\n\nmain :: () {\n    v := 3;\n    a := cas(*v, 3);\n}\n";
    let mut s = session();

    s.open(uri(), 1, text.into()).unwrap();
    s.diagnostics(&uri()).unwrap();
    let tokens = s.semantic_tokens(&uri()).unwrap();

    for (needle, kind) in [
        ("pointer:", SemanticTokenKind::Parameter),
        ("old:", SemanticTokenKind::Parameter),
        ("success:", SemanticTokenKind::Variable),
    ] {
        let position = at_nth(text, needle, 0, 0);
        let token = tokens.iter().find(|t| t.position == position).unwrap();

        assert_eq!(token.kind, kind, "{needle}");
    }
}

#[test]
fn a_completion_keeps_the_types_of_an_intrinsics_parameters() {
    let text = "cas :: (pointer: *$T, old: T) -> (success: bool) #intrinsic;\n\nmain :: () {\n    value: int = 3;\n    success := cas(*value, 3);\n}\n";
    let mut s = session();

    s.open(uri(), 1, text.into()).unwrap();
    s.diagnostics(&uri()).unwrap();
    let parameter = at_nth(text, "old:", 0, 0);
    let result = at_nth(text, "success:", 0, 0);
    let defined = s.definition(&uri(), result).unwrap();

    assert_eq!(hover(&s, parameter), "old: s64");
    assert_eq!(defined.len(), 1);

    // Each completion checks a trial text of `main`, which replaces the instance: in the
    // second, one without the call.
    for position in [at_nth(text, "int", 0, 1), at_nth(text, "*value", 0, 1)] {
        s.completion(&uri(), position).unwrap();

        assert_eq!(hover(&s, parameter), "old: s64");
        assert_eq!(s.definition(&uri(), result).unwrap(), defined);
    }
}
