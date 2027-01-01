//! A hover over a directive that takes an operand describes that use of it.
use jai_language_server::Position;
use test_support::lsp::server::{Expect, Expect::*, Setup};

const ABOUT_CHAR: &str = "The value of a one-character string";

/// Checks the hover on the `#char` of `text`, answered before anything was compiled.
#[track_caller]
fn char_hover(text: &str, expected: &[Expect]) {
    let (mut server, main) = Setup::lean().defer_compiles().open(text);

    server.hover(&main, "#c|har").check(expected);
}

#[test]
fn char_shows_its_literal_and_value() {
    char_hover(
        "x := #char \"0\";\n",
        &[
            Has("#char \"0\""),
            Has("48 (0x30)"),
            Has("u8"),
            Has(ABOUT_CHAR),
        ],
    );
}

#[test]
fn char_shows_the_code_point_of_a_multi_byte_character() {
    char_hover(
        "x := #char \"€\";\n",
        &[Has("8364 (0x20AC)"), Has("does not fit in u8")],
    );
}

#[test]
fn char_reads_an_escape() {
    char_hover("x := #char \"\\n\";\n", &[Has("10 (0x0A)")]);
}

#[test]
fn char_with_a_longer_string_says_what_it_needs() {
    char_hover(
        "x := #char \"ab\";\n",
        &[Has("exactly one character"), Has("2 bytes"), Lacks("(0x")],
    );
}

#[test]
fn char_without_a_string_keeps_the_directive_text() {
    char_hover("x := #char 5;\n", &[Has(ABOUT_CHAR)]);
}

#[test]
fn a_flag_after_a_directive_hovers_as_the_directive() {
    let (mut server, main) = Setup::lean().defer_compiles().open("#run,stallable 1;\n");

    for character in [1, 4, 5, 6, 12] {
        let at = Position {
            line: 0,
            character,
        };
        let hover = server.hover(&main, at);

        hover.check(&[Has("Run code at compile time")]);
        assert_eq!(hover.range.end.character, 14, "column {character}");
    }
}
