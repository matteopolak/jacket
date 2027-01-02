//! Inlay hints over text that no longer parses.
use jai_language_server::{Position, Range};
use test_support::lsp::server::{Edit, Setup};

#[test]
fn a_hint_kept_over_a_syntax_error_inserts_where_it_is_shown() {
    let text = "N :: 1 + 2;\nmain :: () {\n    x := N;\n}\n";
    let (mut server, mut main) = Setup::stdlib().open(text);
    let _ = server.inlay_hints(&main);
    let broken = format!("\n\n{text}(\n");

    server.replace(&mut main, &broken);

    let hints = server.inlay_hint_edits(&main);

    // The type of `N`, two lines further down than it was and inserted there; the hint of `x`
    // has no edit.
    let shown = Position {
        line: 2,
        character: 3,
    };
    let insert = Edit {
        range: Range {
            start: shown,
            end: shown,
        },
        text: " s64 ".to_owned(),
    };
    let x = Position {
        line: 4,
        character: 5,
    };

    assert_eq!(hints, [(shown, Some(insert)), (x, None)], "{broken}");
}
