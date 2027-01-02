//! An edit that cannot be made in the kept compile leaves that compile as it was: the text it
//! checked is answered the same when it comes back. Another open file that does not parse keeps
//! the compile beside the new ones.
use jai_language_server::SemanticTokenKind::{Function, Operator, Variable};
use test_support::lsp::server::{Setup, Token};

/// The tokens of `original`, then of `original` again after `changed` came and went.
fn there_and_back(original: &str, changed: &str) -> (Vec<Token>, Vec<Token>) {
    let mut server = Setup::stdlib().start();
    // Open all along: the file that does not parse.
    let _other = server.open(
        "/tmp/half_typed.jai",
        "helper :: () {\n    x :=\n    y := 1;\n}\n",
    );
    let mut main = server.open("main.jai", original);
    let mut tokens_after = |text: &str| {
        server.replace(&mut main, text);
        server.semantic_tokens(&main)
    };
    let first = tokens_after(original);

    let _ = tokens_after(changed);

    (first, tokens_after(original))
}

#[test]
fn a_macro_keeps_its_tokens_after_an_edit_of_it_is_taken_back() {
    let program = |body: &str| {
        format!(
            "#import \"Basic\";\n\nrelease :: (pointer: *int) #expand {{\n    free(pointer);\n{body}}}\n"
        )
    };
    let original = program("    print(\"%\\n\", pointer.*);\n");
    let (first, again) = there_and_back(&original, &program(""));

    // `free(pointer);` inside the macro, so that two empty lists don't pass.
    let call: Vec<_> = first
        .iter()
        .filter(|t| t.position.line == 3)
        .map(|t| (t.position.character, t.length, t.kind))
        .collect();

    assert_eq!(
        call,
        [
            (4, 4, Function),
            (8, 1, Operator),
            (9, 7, Variable),
            (16, 1, Operator),
            (17, 1, Operator),
        ],
        "{original}\n{first:?}"
    );
    assert_eq!(again, first, "{original}");
}
