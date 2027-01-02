use jai_language_server::{
    DocumentUri, Error, Limits, Position, Range, SemanticTokenKind, Session, SymbolKind, TextChange,
};
use test_support::lsp::server::{Expect::Has, Setup};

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

fn position(line: u32, character: u32) -> Position {
    Position {
        line,
        character,
    }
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
fn requests_clamp_positions_instead_of_failing() {
    let text = "value :: 1;\nmain :: () -> int {return value;}";
    let (mut server, main) = Setup::lean().open(text);

    // An error answer fails the test.
    for at in [position(0, 4000), position(99, 0), position(99, 99)] {
        server.definition(&main, at);
    }

    // The same position, named by line and by a column past the end, finds the same thing.
    assert_eq!(
        server.definition(&main, position(1, 4000)),
        server.definition(&main, position(1, text.len() as u32))
    );
}

#[test]
fn authentic_load_declarations_drive_multifile_navigation() {
    let text = "#load \"lib/answer.jai\";\nmain :: () {answer();}";
    let (mut server, main) = Setup::lean().open(text);
    let found = server.diagnostics(&main);

    assert!(
        found.iter().any(|d| d.code == "source" && d.severity == 2),
        "{found:?}"
    );

    let helper = server.open("lib/answer.jai", "answer :: () -> int {return 42;}");

    assert_eq!(server.diagnostics(&main), []);

    let defs = server.definition(&main, "{|answer();");

    assert_eq!(defs.len(), 1);
    assert_eq!(defs[0].uri, helper.uri());
    assert_eq!(defs[0].range.start, position(0, 0));
    server
        .hover(&main, "{|answer();")
        .check(&[Has("answer :: () -> int")]);
    server
        .completion(&main, "{|answer();")
        .check(&["answer"], &[]);
    server.close(helper);
    assert_eq!(server.definition(&main, "{|answer();"), []);
}

#[test]
fn local_shadowing_and_closed_lookup_do_not_guess_global_or_member_types() {
    let text = "value :: 1; main :: () -> int {value := 2; return value;}";
    let (mut server, mut main) = Setup::lean().open(text);
    let defs = server.definition(&main, "return |value");

    assert_eq!(defs.len(), 1);
    assert!(defs[0].range.start.character > 10, "{defs:?}");
    server.open("unrelated.jai", "other :: 7;");
    server.replace(&mut main, "value :: 1; main :: () -> int {return other;}");
    assert_eq!(server.definition(&main, "return |other"), []);
    server.replace(
        &mut main,
        "value :: 1; main :: () -> int {return object.value;}",
    );
    assert_eq!(server.definition(&main, "object.|value"), []);
}

#[test]
fn incomplete_source_keeps_real_diagnostics_and_tokens_without_running_code() {
    let (mut server, mut main) = Setup::lean().open("main :: (");

    assert_ne!(server.diagnostics(&main), []);
    assert_ne!(server.semantic_tokens(&main), []);

    let symbols = server.document_symbols(&main);

    assert!(symbols.is_empty(), "{symbols:?}");

    // Nothing runs in a workspace that is not trusted.
    server.set_trusted(false);
    server.replace(&mut main, "#run {while true {}} main :: () {}");
    assert_eq!(server.diagnostics(&main), []);

    let symbols = server.document_symbols(&main);

    assert!(symbols.iter().any(|s| s.name == "main"), "{symbols:?}");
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

#[test]
fn jaic_declaration_kinds_scopes_and_file_privacy_are_published() {
    // `SymbolKind` on the wire.
    const NAMESPACE: u8 = 2;
    const ENUM: u8 = 10;
    const FUNCTION: u8 = 12;
    const ENUM_MEMBER: u8 = 22;

    let text = concat!(
        "#load \"helper.jai\";\n",
        "Color :: enum { RED; GREEN; }\n",
        "Lib :: #import \"Basic\";\n",
        "main :: () { for i: 0..3 { } shared(); }",
    );
    let (mut server, main) = Setup::stdlib().open(text);

    server.open(
        "helper.jai",
        "shared :: () -> int { return 1; }\n#scope_file\nhidden :: () -> int { return 2; }",
    );

    let found = server.diagnostics(&main);

    assert!(found.iter().all(|d| d.severity != 1), "{found:?}");

    let symbols = server.document_symbols(&main);
    let named = |name: &str| symbols.iter().find(|s| s.name == name).unwrap();
    let color = named("Color");

    assert_eq!(color.kind, ENUM);
    assert_eq!(color.children.len(), 2);
    assert_eq!(color.children[0].kind, ENUM_MEMBER);
    assert_eq!(named("Lib").kind, NAMESPACE);
    assert_eq!(named("main").kind, FUNCTION);
    server
        .completion(&main, "|shared();")
        .check(&["shared"], &[]);
    // `#scope_file` names stay private.
    server
        .completion(&main, position(3, 0))
        .check(&["Color"], &["hidden"]);
}

#[test]
fn asm_completion_and_hover_work_without_a_type_checker() {
    let text = "main :: () {\n    count: s64 = 0;\n    #asm {\n        r: gpr;\n        popcnt r, co\n    }\n}\n";
    let (mut server, main) = Setup::lean().open(text);

    assert_eq!(server.completion(&main, ", co|").labels(), ["count"]);
    server.completion(&main, ", |co").check(&["r"], &[]);
    server.hover(&main, "pop|cnt").check(&[Has("POPCNT")]);
}
