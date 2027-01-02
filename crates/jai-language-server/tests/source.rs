use jai_language_server::{Position, Range};
use test_support::lsp::server::{Expect::Has, Setup};


pub(crate) fn position(line: u32, character: u32) -> Position {
    Position {
        line,
        character,
    }
}


#[test]
fn requests_clamp_positions_instead_of_failing() {
    // The text ends in a name, so the end of the last line and of the document is on it.
    let text = "value :: 1;\nalias :: value";
    let (mut server, main) = Setup::lean().open(text);
    let declared = Range {
        start: position(0, 0),
        end: position(0, 5),
    };
    // An error answer fails the test.
    let mut found = |at| {
        server
            .definition(&main, at)
            .into_iter()
            .map(|l| l.range)
            .collect::<Vec<_>>()
    };

    // The end of the first line is after its `;`.
    assert_eq!(found(position(0, 4000)), []);

    // A line or a column past the end is the end: the use of `value`.
    for at in [
        position(1, 14),
        position(1, 4000),
        position(99, 0),
        position(99, 99),
    ] {
        assert_eq!(found(at), [declared], "{at:?}");
    }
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
