//! Minimized crashes found by the `lsp` and `lsp_edits` fuzz targets (fuzz/). Each request must
//! answer or fail with an error, never panic.
use serde_json::{Value, json};
use test_support::lsp::position;
use test_support::lsp::server::{Change, Doc, Server, Setup};

/// A server with `text` open as `/workspace/main.jai`.
fn open(setup: Setup, text: &str) -> (Server, Doc) {
    let mut server = setup.start();
    let main = server.open("/workspace/main.jai", text);

    (server, main)
}

/// [`open`] for a server that type-checks against the repository's stdlib.
fn open_checked(text: &str) -> (Server, Doc) {
    open(Setup::stdlib(), text)
}

#[test]
fn completion_after_a_multibyte_separator() {
    // The word being completed starts after a no-break space (two bytes in UTF-8).
    let (mut server, main) = open(Setup::lean(), "x :: 1;\n\u{a0}ab");

    let _ = server.completion(&main, "\u{a0}ab|");
}

#[test]
fn signature_help_for_a_call_at_the_start_of_the_document() {
    // The callee begins at byte 0, so its start must not be computed by subtracting first.
    for text in ["f(1, ", "a.b("] {
        let (mut server, main) = open(Setup::lean(), text);

        let _ = server.signature_help(&main, position(text, text.len()));
    }
}

#[test]
fn queries_on_a_builtin_procedure_name() {
    // `type_info(` while typing: signature help resolved the builtin `type_info` as if it were
    // a declaration, which the resolver treated as unreachable.
    // The text does not parse, so signature help looks the callee up by name.
    let text = "S :: struct { a: s32; }\nmain :> () { x := type_info.y; info := type_info(S";
    let (mut server, main) = open_checked(text);

    for cursor in [
        "type_info|.y",
        "type_info.|y",
        "info := type_info(|S",
        "info := type_info(S|",
    ] {
        let _ = server.signature_help(&main, cursor);
        let _ = server.completion(&main, cursor);

        for method in ["textDocument/hover", "textDocument/definition"] {
            let _ = server.try_query(method, &main, cursor, json!({}));
        }
    }
}

#[test]
fn definition_of_a_builtin_constant() {
    // `OS` is declared by the compiler, not in a file (`Span::NONE`): definition read the
    // source text of that span and indexed past the file table.
    let (mut server, main) = open_checked("#if OS {\n}\nmain :: () {}\n");

    assert_eq!(server.definition(&main, "#if |OS"), [], "{}", main.text());
}

#[test]
fn every_location_query_on_a_builtin_constant() {
    // The same `Span::NONE` reached every query that turns declaration spans into locations or
    // reads their text; each now leaves out what has no file.
    let (mut server, main) = open_checked("#if OS == .LINUX {\n}\nmain :: () { x := OS; }\n");
    let queries: [(&str, Value); 7] = [
        ("textDocument/hover", json!({})),
        ("textDocument/definition", json!({})),
        ("textDocument/typeDefinition", json!({})),
        (
            "textDocument/references",
            json!({ "context": { "includeDeclaration": true } }),
        ),
        ("textDocument/documentHighlight", json!({})),
        ("textDocument/prepareRename", json!({})),
        ("textDocument/rename", json!({ "newName": "y" })),
    ];

    for cursor in ["#if |OS", "x := |OS"] {
        for (method, extra) in &queries {
            let _ = server.try_query(method, &main, cursor, extra.clone());
        }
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
    let (mut server, main) = open_checked(&text);
    let start = std::time::Instant::now();
    let _ = server.diagnostics(&main);

    assert!(
        start.elapsed().as_secs() < 10,
        "{:?} for:\n{text}",
        start.elapsed()
    );
}

/// Deleting a statement of `main` replaces that body in the kept compile, and the constant
/// struct literal declared in it kept the span of its type name from the text before the edit.
#[test]
fn deleting_a_statement_after_a_constant_struct_literal() {
    let text = "Plain :: struct { p: *s64; }\n\nmain :: () {\n    constant :: Plain.{ p = null };\n\n    assert(constant.p == null);\n}\n";
    let (mut server, mut main) = open_checked(text);

    let _ = server.diagnostics(&main);

    server.change(
        &mut main,
        &[Change {
            marked: "    assert(constant.p == null);",
            new: "",
        }],
    );
    let _ = server.diagnostics(&main);
}

/// The diagnostics of a document came in the order the compile found them, which differs between
/// a fresh check and one that replaced an edited body: they are in source order.
#[test]
fn diagnostics_are_in_source_order_after_a_body_edit() {
    let text = "main :: () {\n    first();\n    x := 1;\n}\nB :: #import \"Missing_Two\";\n";
    // Pulled: a publication lists the check's findings before the lints', not in source order.
    let pulling = Setup::stdlib().capabilities(json!({ "textDocument": { "diagnostic": {} } }));
    let (mut server, mut main) = open(pulling, text);

    let _ = server.pull_diagnostics(&main);

    server.change(
        &mut main,
        &[Change {
            marked: "|x| := 1",
            new: "y",
        }],
    );

    let lines: Vec<u32> = server
        .pull_diagnostics(&main)
        .iter()
        .map(|d| d.range.start.line)
        .collect();

    assert!(
        lines.len() > 1 && lines.is_sorted(),
        "{}\n{lines:?}",
        main.text()
    );
}
