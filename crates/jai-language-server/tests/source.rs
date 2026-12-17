use jai_language_server::{
    DiagnosticCode, DiagnosticSeverity, DocumentUri, Error, Limits, Position, Range,
    SemanticTokenKind, Session, SymbolKind, TextChange,
};
use test_support::lsp::at_last;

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
    let mut session = Session::new(Limits::default(), test_support::lsp::lean_environment());
    let name = uri("main.jai");
    let text = "value :: 1;\nmain :: () -> int {return value;}";

    session.open(name.clone(), 1, text.into()).unwrap();

    for at in [position(0, 4000), position(99, 0), position(99, 99)] {
        assert!(session.definition(&name, at).is_ok(), "{at:?}");
    }

    // The same position, named by line and by a column past the end, finds the same thing.
    assert_eq!(
        session.definition(&name, position(1, 4000)).unwrap(),
        session
            .definition(&name, position(1, text.len() as u32))
            .unwrap()
    );
}

#[test]
fn authentic_load_declarations_drive_multifile_navigation() {
    let mut session = Session::new(Limits::default(), test_support::lsp::lean_environment());
    let main = uri("main.jai");
    let helper = uri("lib/answer.jai");
    let text = "#load \"lib/answer.jai\";\nmain :: () {answer();}";

    session.open(main.clone(), 1, text.into()).unwrap();
    assert!(
        session
            .diagnostics(&main)
            .unwrap()
            .iter()
            .any(|d| d.code == DiagnosticCode::Source && d.severity == DiagnosticSeverity::Warning)
    );
    session
        .open(helper.clone(), 1, "answer :: () -> int {return 42;}".into())
        .unwrap();
    assert_eq!(
        session.diagnostics(&main).unwrap(),
        [] as [jai_language_server::Diagnostic; 0]
    );
    let defs = session.definition(&main, at_last(text, "answer")).unwrap();

    assert_eq!(defs.len(), 1);
    assert_eq!(defs[0].uri, helper.as_str());
    assert_eq!(
        defs[0].range.start,
        Position {
            line: 0,
            character: 0
        }
    );
    assert!(
        session
            .hover(&main, at_last(text, "answer"))
            .unwrap()
            .unwrap()
            .contents
            .value
            .contains("answer :: () -> int")
    );
    assert!(
        session
            .completion(&main, at_last(text, "answer"))
            .unwrap()
            .items
            .iter()
            .any(|item| item.label == "answer")
    );
    session.close(&helper).unwrap();
    assert_eq!(
        session.definition(&main, at_last(text, "answer")).unwrap(),
        [] as [jai_language_server::Location; 0]
    );
}

#[test]
fn local_shadowing_and_closed_lookup_do_not_guess_global_or_member_types() {
    let mut session = Session::new(Limits::default(), test_support::lsp::lean_environment());
    let main = uri("main.jai");
    let text = "value :: 1; main :: () -> int {value := 2; return value;}";

    session.open(main.clone(), 1, text.into()).unwrap();
    let defs = session.definition(&main, at_last(text, "value")).unwrap();

    assert_eq!(defs.len(), 1);
    assert!(defs[0].range.start.character > 10);
    session
        .open(uri("unrelated.jai"), 1, "other :: 7;".into())
        .unwrap();
    let updated = "value :: 1; main :: () -> int {return other;}";

    session
        .change(
            &main,
            2,
            &[TextChange {
                range: None,
                range_length: None,
                text: updated.into(),
            }],
        )
        .unwrap();
    assert_eq!(
        session
            .definition(&main, at_last(updated, "other"))
            .unwrap(),
        [] as [jai_language_server::Location; 0]
    );
    let member = "value :: 1; main :: () -> int {return object.value;}";

    session
        .change(
            &main,
            3,
            &[TextChange {
                range: None,
                range_length: None,
                text: member.into(),
            }],
        )
        .unwrap();
    assert_eq!(
        session.definition(&main, at_last(member, "value")).unwrap(),
        [] as [jai_language_server::Location; 0]
    );
}

#[test]
fn incomplete_source_keeps_real_diagnostics_and_tokens_without_running_code() {
    let mut session = Session::new(Limits::default(), test_support::lsp::lean_environment());
    let name = uri("main.jai");

    session.open(name.clone(), 1, "main :: (".into()).unwrap();
    assert_ne!(
        session.diagnostics(&name).unwrap(),
        [] as [jai_language_server::Diagnostic; 0]
    );
    assert_ne!(
        session.semantic_tokens(&name).unwrap(),
        [] as [jai_language_server::SemanticToken; 0]
    );
    assert_eq!(
        session.document_symbols(&name).unwrap(),
        [] as [jai_language_server::DocumentSymbol; 0]
    );
    let never_execute = "#run {while true {}} main :: () {}";

    // Nothing runs in a workspace that is not trusted.
    session.set_trusted(false);

    session
        .change(
            &name,
            2,
            &[TextChange {
                range: None,
                range_length: None,
                text: never_execute.into(),
            }],
        )
        .unwrap();
    assert_eq!(
        session.diagnostics(&name).unwrap(),
        [] as [jai_language_server::Diagnostic; 0]
    );
    let symbols = session.document_symbols(&name).unwrap();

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
    let mut session = Session::new(Limits::default(), test_support::lsp::environment());
    let main = uri("main.jai");
    let helper = uri("helper.jai");
    let text = concat!(
        "#load \"helper.jai\";\n",
        "Color :: enum { RED; GREEN; }\n",
        "Lib :: #import \"Basic\";\n",
        "main :: () { for i: 0..3 { } shared(); }",
    );

    session.open(main.clone(), 1, text.into()).unwrap();
    session
        .open(
            helper.clone(),
            1,
            "shared :: () -> int { return 1; }\n#scope_file\nhidden :: () -> int { return 2; }"
                .into(),
        )
        .unwrap();
    assert!(
        session
            .diagnostics(&main)
            .unwrap()
            .iter()
            .all(|d| d.severity != jai_language_server::DiagnosticSeverity::Error)
    );
    let symbols = session.document_symbols(&main).unwrap();
    let color = symbols.iter().find(|s| s.name == "Color").unwrap();

    assert_eq!(color.kind, SymbolKind::Enum);
    assert_eq!(color.children.len(), 2);
    assert_eq!(color.children[0].kind, SymbolKind::EnumMember);
    assert_eq!(
        symbols.iter().find(|s| s.name == "Lib").unwrap().kind,
        SymbolKind::Namespace
    );
    assert_eq!(
        symbols.iter().find(|s| s.name == "main").unwrap().kind,
        SymbolKind::Function
    );
    let items = session
        .completion(&main, at_last(text, "shared"))
        .unwrap()
        .items;

    assert!(items.iter().any(|item| item.label == "shared"));
    let all = session
        .completion(
            &main,
            Position {
                line: 3,
                character: 0,
            },
        )
        .unwrap()
        .items;

    assert!(
        !all.iter().any(|item| item.label == "hidden"),
        "#scope_file names stay private"
    );
    assert!(all.iter().any(|item| item.label == "Color"));
}

#[test]
fn asm_completion_and_hover_work_without_a_type_checker() {
    let mut session = Session::new(Limits::default(), test_support::lsp::lean_environment());
    let main = uri("main.jai");
    let text = "main :: () {\n    count: s64 = 0;\n    #asm {\n        r: gpr;\n        popcnt r, co\n    }\n}\n";

    session.open(main.clone(), 1, text.into()).unwrap();
    let mut typed = at_last(text, ", co");

    typed.character += 4;
    let labels: Vec<String> = session
        .completion(&main, typed)
        .unwrap()
        .items
        .into_iter()
        .map(|i| i.label)
        .collect();

    assert_eq!(labels, ["count"]);
    let mut operand = at_last(text, ", co");

    operand.character += 2;
    let labels: Vec<String> = session
        .completion(&main, operand)
        .unwrap()
        .items
        .into_iter()
        .map(|i| i.label)
        .collect();

    assert!(labels.contains(&"r".to_string()), "{labels:?}");
    let mut mnemonic = at_last(text, "popcnt");

    mnemonic.character += 3;
    let hover = session.hover(&main, mnemonic).unwrap().expect("hover");

    assert!(
        hover.contents.value.contains("POPCNT"),
        "{}",
        hover.contents.value
    );
}
