//! Parameters of procedures without a body (`#intrinsic`, `#foreign`).

use jai_language_server::SemanticTokenKind;
use test_support::lsp::{at_nth, session, uri};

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
