//! A hover over a directive that takes an operand describes that use of it.
use jai_language_server::{DocumentUri, Limits, Position, Session};

fn hover_on_directive(text: &str) -> String {
    let uri = DocumentUri::parse("file:///lsp-test/main.jai").unwrap();
    let mut s = Session::new(Limits::default(), test_support::lsp::lean_environment());

    s.defer_compiles(true);
    s.open(uri.clone(), 1, text.into()).unwrap();

    let at = Position {
        line: 0,
        character: text.find('#').unwrap() as u32 + 2,
    };

    s.hover(&uri, at).unwrap().expect("hover").contents.value
}

#[test]
fn char_shows_its_literal_and_value() {
    let shown = hover_on_directive("x := #char \"0\";\n");

    assert!(shown.contains("#char \"0\""), "{shown}");
    assert!(shown.contains("48 (0x30)"), "{shown}");
    assert!(shown.contains("u8"), "{shown}");
    assert!(
        shown.contains("The value of a one-character string"),
        "{shown}"
    );
}

#[test]
fn char_shows_the_code_point_of_a_multi_byte_character() {
    let shown = hover_on_directive("x := #char \"€\";\n");

    assert!(shown.contains("8364 (0x20AC)"), "{shown}");
    assert!(shown.contains("does not fit in u8"), "{shown}");
}

#[test]
fn char_reads_an_escape() {
    let shown = hover_on_directive("x := #char \"\\n\";\n");

    assert!(shown.contains("10 (0x0A)"), "{shown}");
}

#[test]
fn char_with_a_longer_string_says_what_it_needs() {
    let shown = hover_on_directive("x := #char \"ab\";\n");

    assert!(shown.contains("exactly one character"), "{shown}");
    assert!(shown.contains("2 bytes"), "{shown}");
    assert!(!shown.contains("(0x"), "{shown}");
}

#[test]
fn char_without_a_string_keeps_the_directive_text() {
    let shown = hover_on_directive("x := #char 5;\n");

    assert!(
        shown.contains("The value of a one-character string"),
        "{shown}"
    );
}

#[test]
fn a_flag_after_a_directive_hovers_as_the_directive() {
    let uri = DocumentUri::parse("file:///lsp-test/main.jai").unwrap();
    let mut s = Session::new(Limits::default(), test_support::lsp::lean_environment());

    s.defer_compiles(true);
    s.open(uri.clone(), 1, "#run,stallable 1;\n".into())
        .unwrap();

    for character in [1, 4, 5, 6, 12] {
        let at = Position {
            line: 0,
            character,
        };
        let hover = s.hover(&uri, at).unwrap().expect("hover");

        assert!(
            hover.contents.value.contains("Run code at compile time"),
            "{character}: {}",
            hover.contents.value
        );
        assert_eq!(hover.range.end.character, 14, "{character}");
    }
}
