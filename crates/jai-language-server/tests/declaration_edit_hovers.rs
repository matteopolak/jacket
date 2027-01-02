//! Hovers and colors that do not depend on the order of earlier checks and edits.
use jai_language_server::{Position, SemanticTokenKind};
use test_support::lsp::server::{Doc, Server, Setup};


/// [`kinds_on_line`] for what the server answers a client.
fn shown_kinds_on_line(server: &mut Server, doc: &Doc, word: &str) -> Vec<String> {
    let tokens = server.semantic_tokens(doc);

    on_line(
        tokens.into_iter().map(|t| (t.position, t.kind)),
        doc.text(),
        word,
    )
}

pub(crate) fn on_line(
    tokens: impl Iterator<Item = (Position, SemanticTokenKind)>,
    text: &str,
    word: &str,
) -> Vec<String> {
    let line = text[..text.find(word).unwrap()].matches('\n').count() as u32;

    tokens
        .filter(|(position, _)| position.line == line)
        .map(|(position, kind)| format!("{}:{kind:?}", position.character))
        .collect()
}

/// A server with `text` on disk as the `main.jai` of its workspace, and that file open.
fn on_disk(text: &str) -> (Server, Doc) {
    let mut server = Setup::stdlib().project(&[("main.jai", text)]).start();
    let main = server.open_disk("main.jai");

    (server, main)
}


const TWO_INSTANCES: &str = "#import \"Basic\";\n\
    ident :: (x: $T) -> T {\n    return x;\n}\n\
    main :: () {\n    print(\"%\\n\", ident(2.5));\n}\n";

#[test]
fn the_types_a_polymorphic_parameter_stands_for_are_listed_in_one_order_whichever_instance_came_first()
 {
    let (mut s, mut main) = on_disk(TWO_INSTANCES);
    // The first edit may still compile the program the file belongs to.
    let first = TWO_INSTANCES.replace("return x;", "return (x);");

    s.replace(&mut main, &first);
    let _ = s.diagnostics(&main);

    // A caller written before `main` makes its instance after the one `main` made.
    let called = first.replace(
        "main :: ",
        "user :: () -> s64 {\n    return ident(5);\n}\nmain :: ",
    );

    s.replace(&mut main, &called);

    let (mut fresh, fresh_main) = on_disk(&called);
    let hovered = |s: &mut Server, doc: &Doc, cursor: &str| {
        s.try_hover(doc, cursor).map(|h| (h.text, h.kind, h.range))
    };

    for cursor in ["$|T", "x: $|T", "-> |T"] {
        let expected = hovered(&mut fresh, &fresh_main, cursor);

        assert_eq!(
            expected.as_ref().map(|h| &*h.0),
            Some("T :: float32\nT :: s64"),
            "{cursor}"
        );
        assert_eq!(hovered(&mut s, &main, cursor), expected, "{cursor}");
    }
}

const ENUM_ALONE: &str = "Shared :: enum u32 {\n    IMPORTED :: 3;\n}\n";

#[test]
fn a_type_called_outside_any_body_is_colored_as_a_type_right_after_it_is_typed() {
    let called = format!("{ENUM_ALONE}\n    Shared()");
    let (mut s, mut main) = on_disk(ENUM_ALONE);
    let _ = s.diagnostics(&main);
    let _ = s.semantic_tokens(&main);

    s.replace(&mut main, &called);

    let (mut fresh, fresh_main) = on_disk(&called);
    let edited = shown_kinds_on_line(&mut s, &main, "Shared()");

    assert_eq!(
        edited,
        shown_kinds_on_line(&mut fresh, &fresh_main, "Shared()")
    );
    assert!(edited.contains(&"4:Type".to_string()), "{edited:?}");
}
