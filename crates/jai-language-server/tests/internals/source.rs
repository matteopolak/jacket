//! Edits of a session's documents, and its limits.

use jai_language_server::{
    DocumentUri, Error, Limits, Position, Range, SemanticTokenKind, Session, SymbolKind, TextChange,
};

use crate::source::position;

fn uri(name: &str) -> DocumentUri {
    DocumentUri::parse(&format!("file:///workspace/{name}")).unwrap()
}

fn edit(start: Position, end: Position, text: &str) -> TextChange {
    TextChange {
        range: Some(Range {
            start,
            end,
        }),
        range_length: None,
        text: text.into(),
    }
}

#[test]
fn utf16_crlf_surrogates_and_versioned_edits_are_atomic() {
    let mut session = Session::new(Limits::default(), test_support::lsp::lean_environment());
    let name = uri("main.jai");
    let original = "// 🦀\r\nvalue :: 1;\r\nmain :: () -> int {return value;}";

    session.open(name.clone(), 1, original.into()).unwrap();
    let pinned = session.source_snapshot();
    let invalid = edit(
        Position {
            line: 0,
            character: 5,
        },
        Position {
            line: 0,
            character: 4,
        },
        "x",
    );

    assert!(matches!(
        session.change(&name, 2, &[invalid]),
        Err(Error::InvalidEdit(_))
    ));
    assert_eq!(session.document_text(&name).unwrap(), original);
    assert_eq!(session.version(&name).unwrap(), 1);
    let change = TextChange {
        range: Some(Range {
            start: Position {
                line: 0,
                character: 3,
            },
            end: Position {
                line: 0,
                character: 5,
            },
        }),
        range_length: Some(2),
        text: "é".into(),
    };

    session.change(&name, 2, &[change]).unwrap();
    assert!(
        session
            .document_text(&name)
            .unwrap()
            .starts_with("// é\r\n")
    );
    assert!(matches!(
        session.change(&name, 2, &[]),
        Err(Error::StaleVersion)
    ));
    assert_eq!(pinned.read("/workspace/main.jai"), Some(original));
    assert_eq!(pinned.read("/etc/passwd"), None);
    assert_eq!(pinned.read("/workspace/../../etc/passwd"), None);
}

#[test]
fn a_late_invalid_edit_rolls_back_the_entire_change_batch() {
    let mut session = Session::new(Limits::default(), test_support::lsp::lean_environment());
    let name = uri("main.jai");
    let text = "value :: 1;";

    session.open(name.clone(), 1, text.into()).unwrap();
    let changes = [
        edit(
            Position {
                line: 0,
                character: 9,
            },
            Position {
                line: 0,
                character: 10,
            },
            "2",
        ),
        edit(
            Position {
                line: 0,
                character: 5,
            },
            Position {
                line: 0,
                character: 4,
            },
            "x",
        ),
    ];

    assert!(session.change(&name, 2, &changes).is_err());
    assert_eq!(session.document_text(&name).unwrap(), text);
    assert_eq!(session.version(&name).unwrap(), 1);
}

#[test]
fn edits_clamp_positions_like_requests() {
    let mut session = Session::new(Limits::default(), test_support::lsp::lean_environment());
    let name = uri("main.jai");

    session
        .open(name.clone(), 1, "ab\n// 🦀 c\nz".into())
        .unwrap();
    // Past the end of a line: the end of that line.
    let past_column = edit(position(0, 99), position(0, 99), "!");

    session.change(&name, 2, &[past_column]).unwrap();
    assert_eq!(session.document_text(&name).unwrap(), "ab!\n// 🦀 c\nz");
    // Inside a surrogate pair: the start of the character, so the crab is replaced whole.
    let inside_pair = edit(position(1, 4), position(1, 5), "x");

    session.change(&name, 3, &[inside_pair]).unwrap();
    assert_eq!(session.document_text(&name).unwrap(), "ab!\n// x c\nz");
    // Past the last line: the end of the document.
    let past_line = edit(position(99, 0), position(99, 7), "?");

    session.change(&name, 4, &[past_line]).unwrap();
    assert_eq!(session.document_text(&name).unwrap(), "ab!\n// x c\nz?");
    // A whole-document replacement and a later edit still agree about the lines.
    let again = edit(position(2, 1), position(2, 99), "\nw");

    session.change(&name, 5, &[again]).unwrap();
    assert_eq!(session.document_text(&name).unwrap(), "ab!\n// x c\nz\nw");
    let last = edit(position(3, 99), position(99, 99), "v");

    session.change(&name, 6, &[last]).unwrap();
    assert_eq!(session.document_text(&name).unwrap(), "ab!\n// x c\nz\nwv");
}

#[test]
fn resource_admission_and_source_symbol_ranges_are_bounded() {
    let mut session = Session::new(
        Limits {
            documents: 1,
            document_bytes: 128,
            ..Limits::default()
        },
        test_support::lsp::lean_environment(),
    );
    let name = uri("main.jai");
    let text = "Thing :: struct {field: int;}; value :: \"🦀\";";

    session.open(name.clone(), 1, text.into()).unwrap();
    let rows = session.document_symbols(&name).unwrap();

    assert_eq!(rows[0].name, "Thing");
    assert_eq!(rows[0].kind, SymbolKind::Struct);
    assert_eq!(rows[0].children[0].name, "field");
    assert_eq!(rows[0].children[0].kind, SymbolKind::Property);
    assert!(matches!(
        session.open(uri("extra.jai"), 1, "x::1;".into()),
        Err(Error::Limit(_))
    ));
    assert!(matches!(
        session.change(
            &name,
            2,
            &[TextChange {
                range: None,
                range_length: None,
                text: "x".repeat(129)
            }]
        ),
        Err(Error::Limit(_))
    ));
    let data = session.semantic_tokens(&name).unwrap();

    assert!(
        data.iter()
            .any(|entry| entry.kind == SemanticTokenKind::String && entry.length == 4),
        "a quoted supplementary Unicode character occupies four UTF-16 units"
    );
    assert!(DocumentUri::parse("file://remote/etc/passwd").is_err());
    assert!(DocumentUri::parse("file:///../escape.jai").is_err());
    assert!(DocumentUri::parse("file:///workspace/bad%00name.jai").is_err());
}
