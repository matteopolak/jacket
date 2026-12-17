//! Minimized crashes found by the `lsp` and `lsp_edits` fuzz targets (fuzz/). Each request must
//! answer or fail with an error, never panic.
use jai_language_server::{DocumentUri, Limits, Position, Range, Session, TextChange};
use test_support::lsp::{file_uri, session};

fn open(text: &str) -> (Session, DocumentUri) {
    open_in(
        Session::new(Limits::default(), test_support::lsp::lean_environment()),
        text,
    )
}

/// [`open`] in a session that type-checks against the repository's stdlib.
fn open_checked(text: &str) -> (Session, DocumentUri) {
    open_in(session(), text)
}

fn open_in(mut session: Session, text: &str) -> (Session, DocumentUri) {
    let uri = file_uri("/workspace/main.jai");

    session.open(uri.clone(), 1, text.into()).unwrap();
    (session, uri)
}

#[test]
fn completion_after_a_multibyte_separator() {
    // The word being completed starts after a no-break space (two bytes in UTF-8).
    let (session, uri) = open("x :: 1;\n\u{a0}ab");
    let position = Position {
        line: 1,
        character: 3,
    };

    assert!(session.completion(&uri, position).is_ok());
}

#[test]
fn signature_help_for_a_call_at_the_start_of_the_document() {
    // The callee begins at byte 0, so its start must not be computed by subtracting first.
    for text in ["f(1, ", "a.b("] {
        let (session, uri) = open(text);
        let position = Position {
            line: 0,
            character: text.len() as u32,
        };

        assert!(session.signature_help(&uri, position).is_ok());
    }
}

#[test]
fn queries_on_a_builtin_procedure_name() {
    // `type_info(` while typing: signature help resolved the builtin `type_info` as if it were
    // a declaration, which the resolver treated as unreachable.
    // The text does not parse, so signature help looks the callee up by name.
    let text = "S :: struct { a: s32; }\nmain :> () { x := type_info.y; info := type_info(S";
    let (session, uri) = open_checked(text);

    for (line, character) in [(1, 27), (1, 28), (1, 49), (1, 50)] {
        let position = Position {
            line,
            character,
        };

        assert!(session.signature_help(&uri, position).is_ok());
        assert!(session.completion(&uri, position).is_ok());
        let _ = session.hover(&uri, position);
        let _ = session.definition(&uri, position);
    }
}

#[test]
fn definition_of_a_builtin_constant() {
    // `OS` is declared by the compiler, not in a file (`Span::NONE`): definition read the
    // source text of that span and indexed past the file table.
    let (session, uri) = open_checked("#if OS {\n}\nmain :: () {}\n");
    let position = Position {
        line: 0,
        character: 4,
    };
    let found = session.definition(&uri, position);

    assert!(found.as_ref().is_ok_and(Vec::is_empty), "{found:?}");
}

#[test]
fn every_location_query_on_a_builtin_constant() {
    // The same `Span::NONE` reached every query that turns declaration spans into locations or
    // reads their text; each now leaves out what has no file.
    let (session, uri) = open_checked("#if OS == .LINUX {\n}\nmain :: () { x := OS; }\n");

    for (line, character) in [(0, 4), (2, 18)] {
        let position = Position {
            line,
            character,
        };
        let _ = session.hover(&uri, position);
        let _ = session.definition(&uri, position);
        let _ = session.type_definition(&uri, position);
        let _ = session.references(&uri, position, true);
        let _ = session.document_highlights(&uri, position);
        let _ = session.prepare_rename(&uri, position);
        let _ = session.rename(&uri, position, "y");
    }
}

/// Each failing operand was checked again by the recovery of the expression around it, so a chain
/// of operators over an unknown name took time doubling with its length.
#[test]
fn a_long_chain_of_operators_over_unknown_names_checks_in_linear_time() {
    let text = format!(
        "main :: () {{\n    owned := copy_string(\"a\");\n    P.Name{}tor.add_file(owned, true);\n}}\n",
        "+".repeat(120)
    );
    let (session, uri) = open_checked(&text);
    let start = std::time::Instant::now();
    let _ = session.diagnostics(&uri);

    assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
}

/// Deleting a statement of `main` replaces that body in the kept compile, and the constant
/// struct literal declared in it kept the span of its type name from the text before the edit.
#[test]
fn deleting_a_statement_after_a_constant_struct_literal() {
    let text = "Plain :: struct { p: *s64; }\n\nmain :: () {\n    constant :: Plain.{ p = null };\n\n    assert(constant.p == null);\n}\n";
    let (mut session, uri) = open_checked(text);

    let _ = session.diagnostics(&uri);
    let line = "    assert(constant.p == null);";
    let change = TextChange {
        range: Some(Range {
            start: Position {
                line: 5,
                character: 0,
            },
            end: Position {
                line: 5,
                character: line.len() as u32,
            },
        }),
        range_length: None,
        text: String::new(),
    };

    session.change(&uri, 2, &[change]).unwrap();
    assert!(session.diagnostics(&uri).is_ok());
}

/// The diagnostics of a document came in the order the compile found them, which differs between
/// a fresh check and one that replaced an edited body: they are in source order.
#[test]
fn diagnostics_are_in_source_order_after_a_body_edit() {
    let text = "main :: () {\n    first();\n    x := 1;\n}\nB :: #import \"Missing_Two\";\n";
    let (mut session, uri) = open_checked(text);

    let _ = session.diagnostics(&uri);
    let change = TextChange {
        range: Some(Range {
            start: Position {
                line: 2,
                character: 4,
            },
            end: Position {
                line: 2,
                character: 5,
            },
        }),
        range_length: None,
        text: "y".into(),
    };

    session.change(&uri, 2, &[change]).unwrap();
    let lines: Vec<u32> = session
        .diagnostics(&uri)
        .unwrap()
        .iter()
        .map(|d| d.range.start.line)
        .collect();

    assert!(lines.len() > 1 && lines.is_sorted(), "{lines:?}");
}
