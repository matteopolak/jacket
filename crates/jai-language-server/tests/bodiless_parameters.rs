//! Parameters of procedures without a body (`#intrinsic`, `#foreign`).

use jai_language_server::SemanticTokenKind;
use test_support::lsp::server::{Expect::*, Setup};

#[test]
fn semantic_tokens_read_a_parameter_of_a_procedure_without_a_body_as_one() {
    let text = "cas :: (pointer: *$T, old: T) -> (success: bool) #intrinsic;\n\nmain :: () {\n    v := 3;\n    a := cas(*v, 3);\n}\n";
    let (mut server, main) = Setup::stdlib().open(text);

    let _ = server.diagnostics(&main);
    let tokens = server.semantic_tokens(&main);

    for (cursor, kind) in [
        ("pointer:", SemanticTokenKind::Parameter),
        ("old:", SemanticTokenKind::Parameter),
        ("success:", SemanticTokenKind::Variable),
    ] {
        let position = main.position(cursor);
        let token = tokens.iter().find(|t| t.position == position);

        assert_eq!(token.map(|t| t.kind), Some(kind), "{cursor} in:\n{text}");
    }
}

#[test]
fn a_completion_keeps_the_types_of_an_intrinsics_parameters() {
    let text = "cas :: (pointer: *$T, old: T) -> (success: bool) #intrinsic;\n\nmain :: () {\n    value: int = 3;\n    success := cas(*value, 3);\n}\n";
    let (mut server, main) = Setup::stdlib().open(text);

    let _ = server.diagnostics(&main);
    let defined = server.definition(&main, "success:");

    server.hover(&main, "old:").check(&[Is("old: s64")]);
    assert_eq!(defined.len(), 1, "{defined:?}");

    // Each completion checks a trial text of `main`, which replaces the instance: in the
    // second, one without the call.
    for (cursor, offered) in [("value: i|nt", "int"), ("*|value", "value")] {
        server.completion(&main, cursor).check(&[offered], &[]);

        server.hover(&main, "old:").check(&[Is("old: s64")]);
        assert_eq!(server.definition(&main, "success:"), defined, "{cursor}");
    }
}
