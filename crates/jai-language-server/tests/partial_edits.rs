//! Original standalone IDE fixtures, independent of any library implementation.
use std::sync::Arc;

use test_support::lsp::server::{Change, Diagnostic, Doc, Expect, Server, Setup};
use test_support::lsp::{at, position};

fn lean(text: &str) -> (Server, Doc) {
    Setup::lean().open(text)
}

/// The published errors of `doc`.
fn errors(server: &mut Server, doc: &Doc) -> Vec<Diagnostic> {
    let mut found = server.diagnostics(doc);

    found.retain(|d| d.severity == 1);
    found
}

/// The names of the top-level symbols of `doc`.
fn symbols(server: &mut Server, doc: &Doc) -> Vec<String> {
    let found = server.document_symbols(doc);

    found.into_iter().map(|symbol| symbol.name).collect()
}

/// The one definition of what is at `cursor` starts where `declaration` does in `doc`.
#[track_caller]
fn defines(server: &mut Server, doc: &Doc, cursor: &str, declaration: &str) {
    let found = server.definition(doc, cursor);

    assert_eq!(found.len(), 1, "{cursor}: {found:?}\nin:\n{}", doc.text());
    assert_eq!(
        found[0].range.start,
        at(doc.text(), declaration),
        "{cursor} leads to {declaration:?}\nin:\n{}",
        doc.text()
    );
}

#[test]
fn custom_for_keyword_uses_selected_overload_without_changing_operand_reference() {
    let text = r"For_Flags :: u8;
Bag :: struct { count: int; }
Other :: struct { count: int; }
for_expansion :: (b: Other, body: Code, flags: For_Flags) #expand {
    for 0..b.count { `it := 1; #insert body; }
}
for_expansion :: (b: *Bag, body: Code, flags: For_Flags) #expand {
    for 0..b.count { `it := 2; #insert body; }
}
main :: () {
    collection: Bag;
    for item: collection { result := item; }
    for n: 0..3 { result := n; }
    array: [3] int;
    for value: array { result := value; }
}
";
    let (mut server, main) = lean(text);

    assert_eq!(errors(&mut server, &main), []);
    defines(&mut server, &main, "for item", "for_expansion :: (b: *Bag");
    let defs = server.definition(&main, "for item");
    let keyword_byte = text.find("for item").unwrap();

    for delta in 1..3 {
        assert_eq!(
            server.definition(&main, position(text, keyword_byte + delta)),
            defs,
            "every character of the keyword must select the same expansion"
        );
    }

    defines(&mut server, &main, "collection {", "collection: Bag");

    for cursor in ["for n:", "for value:"] {
        assert_eq!(server.definition(&main, cursor), [], "{cursor}");
    }
}

#[test]
fn partial_statement_preserves_syntax_and_semantics_after_it() {
    let text = "Record :: struct { field: int; }\nmain :: () {\n    before := 10;\n    broken := (\n    after: Record;\n    answer := before + after.field;\n}\nlast :: () {}\n";

    assert!(jaic::parser::parse_file(jaic::source::FileId(0), text).is_err());
    let (mut server, main) = lean(text);
    let found = symbols(&mut server, &main);

    assert!(found.iter().any(|name| name == "last"), "{found:?}");
    server
        .hover(&main, "after.field")
        .check(&[Expect::StartsWith("after: Record")]);
    defines(&mut server, &main, "before +", "before :=");
    let items = server.completion(&main, "after.|field");

    items.check(&["field"], &[]);
    let diagnostics = server.diagnostics(&main);

    assert_ne!(diagnostics, []);
    assert!(
        diagnostics
            .iter()
            .all(|d| (3..=4).contains(&d.range.start.line)),
        "{diagnostics:?}"
    );
}

#[test]
fn named_generic_aliased_and_explicit_custom_iterations_resolve_actual_procedures() {
    for (declaration, extra, loop_header) in [
        (
            "walk :: (b: Bag, body: Code, flags: For_Flags)",
            "",
            "for :walk item: collection",
        ),
        (
            "walk :: (b: *Bag, body: Code, flags: For_Flags)",
            "",
            "for :walk item: collection",
        ),
        (
            "walk :: (b: $T, body: Code, flags: For_Flags)",
            "",
            "for :walk item: collection",
        ),
        (
            "walk :: (b: Bag, body: Code, flags: For_Flags)",
            "alias :: walk;",
            "for :alias item: collection",
        ),
        (
            "walk :: (b: Bag, body: Code, flags: For_Flags)",
            "for_expansion :: walk;",
            "for item: collection",
        ),
        (
            "walk :: (b: Bag, body: Code, flags: For_Flags)",
            "",
            "for item: walk(collection)",
        ),
        (
            "walk :: (b: *$T, body: Code, flags: For_Flags)",
            "",
            "for :walk item: collection",
        ),
    ] {
        let text = format!(
            "For_Flags :: u8;\nBag :: struct {{ count: int; }}\n{declaration} #expand {{\n    for 0..b.count {{ `it := 7; #insert body; }}\n}}\n{extra}\nmain :: () {{\n    collection: Bag;\n    {loop_header} {{ result := item; }}\n}}\n"
        );
        let (mut server, main) = lean(&text);
        let found = errors(&mut server, &main);

        assert!(found.is_empty(), "{loop_header}: {found:?}");
        defines(&mut server, &main, loop_header, declaration);
    }
}

#[test]
fn imported_custom_iteration_navigates_to_its_source() {
    let library = "Bag :: struct { count: int; }\nFor_Flags :: u8;\nfor_expansion :: (b: Bag, body: Code, flags: For_Flags) #expand {\n    for 0..b.count { `it := 7; #insert body; }\n}\n";
    let text = "#import,file \"iterator.jai\";\nmain :: () {\n    collection: Bag;\n    for item: collection { result := item; }\n}\n";
    let mut server = Setup::lean().start();
    let mut imported = server.open("iterator.jai", library);
    let mut main = server.open("main.jai", text);
    let leads_to_library = |server: &mut Server, main: &Doc, imported: &Doc| {
        let defs = server.definition(main, "for item");

        assert_eq!(defs.len(), 1, "{defs:?}; {:?}", server.diagnostics(main));
        assert_eq!(defs[0].uri, imported.uri(), "{defs:?}");
        assert_eq!(defs[0].range.start, at(imported.text(), "for_expansion"));
    };

    leads_to_library(&mut server, &main, &imported);

    // The macro is found through the collection type's home scope, without
    // importing its name into the caller's visible overload set.
    let qualified = text
        .replace(
            "#import,file \"iterator.jai\";",
            "P :: #import,file \"iterator.jai\";",
        )
        .replace("collection: Bag", "collection: P.Bag");

    server.replace(&mut main, &qualified);
    leads_to_library(&mut server, &main, &imported);

    let incomplete = library.replace("`it := 7;", "`it := (");

    server.replace(&mut imported, &incomplete);
    leads_to_library(&mut server, &main, &imported);
}

#[test]
fn semantic_error_keeps_later_independent_locals_and_reports_both_errors() {
    let text = "main :: () {\n    broken := missing_name;\n    healthy := 42;\n    result := healthy + 1;\n    another := other_missing;\n}\n";
    let (mut server, main) = lean(text);

    server
        .hover(&main, "healthy +")
        .check(&[Expect::Is("healthy: s64")]);
    defines(&mut server, &main, "healthy +", "healthy :=");
    let found = errors(&mut server, &main);

    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found.iter().any(|d| d.message.contains("missing_name")),
        "{found:?}"
    );
    assert!(
        found.iter().any(|d| d.message.contains("other_missing")),
        "{found:?}"
    );
}

#[test]
fn missing_close_brace_keeps_procedure_locals_and_next_global_separate() {
    let text = "main :: () {\n    local := 42;\n    result := local + 1;\nnext :: () {\n    local := false;\n    result := local;\n}\n";
    let (mut server, main) = lean(text);
    let found = symbols(&mut server, &main);

    assert!(found.iter().any(|name| name == "next"), "{found:?}");
    server
        .hover(&main, "local +")
        .check(&[Expect::Is("local: s64")]);
    defines(&mut server, &main, "local;\n}", "local := false");
}

#[test]
fn recovered_or_semantically_invalid_bodies_cannot_run_at_compile_time() {
    use std::path::Path;

    use jaic::ide::IdeFacts;
    use jaic::sema::{Compiler, Options, VirtualFs};

    for broken in [
        "bad := (",
        "bad := missing_name;",
        "same :: 1; same :: 2;",
        "push_context,defer_pop unknown;",
    ] {
        let source = format!(
            "Context :: struct {{ state: int; }}\ndamaged :: () -> int {{\n    {broken}\n    healthy := 42;\n    return healthy;\n}}\n#run damaged();\n"
        );

        for editor in [false, true] {
            let mut fs = VirtualFs::default();

            fs.insert("/partial-edits/main.jai", source.as_bytes());
            let mut options = Options::host();

            options.runtime_support = false;
            options.stack_trace = false;
            let mut compiler = Compiler::new(options, Arc::new(fs));

            if editor {
                compiler
                    .ed
                    .record(IdeFacts::new(vec![jaic::ide::IdeRoot::under(
                        "/partial-edits/",
                    )]));
            }

            assert!(
                compiler
                    .compile_program(Path::new("/partial-edits/main.jai"))
                    .is_err(),
                "invalid body executed: {source}"
            );
        }
    }

    let source = "damaged :: () -> int #expand {\n    bad := (\n    return 42;\n}\ncaller :: () -> int { return damaged(); }\n#run caller();\n";
    let mut fs = VirtualFs::default();

    fs.insert("/partial-edits/main.jai", source.as_bytes());
    let mut options = Options::host();

    options.runtime_support = false;
    options.stack_trace = false;
    let mut compiler = Compiler::new(options, Arc::new(fs));

    compiler
        .ed
        .record(IdeFacts::new(vec![jaic::ide::IdeRoot::under(
            "/partial-edits/",
        )]));
    assert!(
        compiler
            .compile_program(Path::new("/partial-edits/main.jai"))
            .is_err(),
        "a recovered macro ran as valid code"
    );
}

#[test]
fn unicode_incremental_edit_and_restore_never_reuse_the_old_definition() {
    let good = "main :: () {\n    label := \"😀é\"; value := 1;\n    result := value + 1;\n}\nlast :: () {}\n";
    let (mut server, mut main) = lean(good);
    // The edit leaves the marker's text behind, so the position is taken before it.
    let use_of_value = main.position("value +");

    assert_eq!(server.definition(&main, use_of_value).len(), 1);
    server.change(
        &mut main,
        &[Change {
            marked: "|value := 1;|",
            new: "bad := (",
        }],
    );
    assert_eq!(server.definition(&main, use_of_value), []);
    let found = symbols(&mut server, &main);

    assert!(found.iter().any(|name| name == "last"), "{found:?}");
    let fixed = good
        .replace("value := 1", "value := false")
        .replace("value + 1", "value");

    server.replace(&mut main, &fixed);
    server
        .hover(&main, "value;\n}")
        .check(&[Expect::Is("value: bool")]);
    defines(&mut server, &main, "value;\n}", "value := false");
}

#[test]
fn incremental_damage_to_opaque_lexemes_keeps_their_contents_opaque() {
    for (opaque, damage) in [
        ("/*\nfake :: () {}\n*/", "/*\nfake :: () {}\n*"),
        (
            "text :: #string END\nfake :: () {}\nEND",
            "text :: #string EN\nfake :: () {}\nEND",
        ),
        ("text :: \"hello\";", "text :: \"hel"),
    ] {
        let good = format!(
            "{opaque}\nmain :: () {{\n    healthy := 42;\n    result := healthy + 1;\n}}\n"
        );
        let bad = good.replacen(opaque, damage, 1);
        let (mut server, mut main) = lean(&good);
        let found = symbols(&mut server, &main);

        assert!(found.iter().any(|name| name == "main"), "{found:?}");
        server.replace(&mut main, &bad);
        let found = symbols(&mut server, &main);

        assert!(
            found.iter().any(|name| name == "main"),
            "{damage}: {found:?}"
        );
        assert!(
            !found.iter().any(|name| name == "fake"),
            "exposed opaque contents: {damage}"
        );
        server
            .hover(&main, "healthy +")
            .check(&[Expect::Is("healthy: s64")]);
        assert!(
            !server.diagnostics(&main).is_empty(),
            "damage lost diagnostics: {damage}"
        );
        server.replace(&mut main, &good);
        let found = symbols(&mut server, &main);

        assert!(found.iter().any(|name| name == "main"), "{found:?}");
    }
}

#[test]
fn lexical_recovery_keeps_same_line_unicode_definition_positions() {
    let good = "/*漢😀é*/ main :: () { healthy := 42; result := healthy + 1; }\n";
    let bad = good.replacen("*/", "*", 1);
    let (mut server, mut main) = lean(good);

    server.replace(&mut main, &bad);
    defines(&mut server, &main, "healthy +", "healthy :=");
}

#[test]
fn excessive_nesting_recovers_the_next_declaration_without_building_a_deep_tree() {
    // Match the existing core parser depth test and production compiler stack.
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(|| {
            let text = format!("damaged :: () {{ {}\nlast :: () {{}}\n", "{".repeat(4000));
            let parsed = jaic::parser::parse_file_ide(jaic::source::FileId(0), &text);

            assert!(
                parsed
                    .diagnostics
                    .iter()
                    .any(|d| d.message.contains("nested too deeply"))
            );
            assert!(parsed.file.stmts.iter().any(
        |s| matches!(&s.kind, jaic::ast::StmtKind::Decl(d) if d.names[0].name.as_str() == "last")
    ));
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn custom_keyword_selection_survives_a_partial_body_and_clears_after_operand_change() {
    let good = "For_Flags :: u8;\nBag :: struct { count: int; }\nfor_expansion :: (b: Bag, body: Code, flags: For_Flags) #expand {\n    for 0..b.count { `it := 1; #insert body; }\n}\nmain :: () {\n    collection: Bag;\n    for item: collection {\n        result := item;\n    }\n}\n";
    let (mut server, mut main) = lean(good);
    let bad = good.replace("result := item;", "result := (");

    server.replace(&mut main, &bad);
    defines(&mut server, &main, "for item", "for_expansion");
    let array = good.replace("collection: Bag;", "collection: [3] int;");

    server.replace(&mut main, &array);
    assert_eq!(server.definition(&main, "for item"), []);
    defines(&mut server, &main, "collection {", "collection: [3]");
}

#[test]
fn generic_loop_site_retains_all_actual_selected_expansions() {
    let text = "For_Flags :: u8;\nBag :: struct { count: int; }\nOther :: struct { count: int; }\nfor_expansion :: (b: Bag, body: Code, flags: For_Flags) #expand { for 0..b.count { `it := 1; #insert body; } }\nfor_expansion :: (b: Other, body: Code, flags: For_Flags) #expand { for 0..b.count { `it := 2; #insert body; } }\nvisit :: (bag: $T) { for item: bag { result := item; } }\nmain :: () { first: Bag; second: Other; visit(first); visit(second); }\n";
    let (mut server, mut main) = lean(text);
    let defs = server.definition(&main, "for item");
    let starts: std::collections::BTreeSet<_> = defs.iter().map(|d| d.range.start).collect();

    assert_eq!(
        starts,
        [
            at(text, "for_expansion :: (b: Bag"),
            at(text, "for_expansion :: (b: Other")
        ]
        .into_iter()
        .collect()
    );

    let generic = "For_Flags :: u8;\nBag :: struct { count: int; }\nOther :: struct { count: int; }\nfor_expansion :: (b: $T, body: Code, flags: For_Flags) #expand { for 0..b.count { `it := 1; #insert body; } }\nvisit :: (bag: $T) { for item: bag { result := item; } }\nmain :: () { first: Bag; second: Other; visit(first); visit(second); }\n";

    server.replace(&mut main, generic);
    let defs = server.definition(&main, "for item");

    assert_eq!(
        defs.len(),
        1,
        "instances of one generic source declaration: {defs:?}"
    );
    assert_eq!(defs[0].range.start, at(generic, "for_expansion"));
}

#[test]
fn fresh_unfinished_quote_does_not_hide_recovered_identifier_tokens() {
    let text = "broken :: \"unfinished\nmain :: () { healthy := 42; result := healthy + 1; }\nother :: \"closed\";\n";
    let (mut server, main) = lean(text);

    server
        .hover(&main, "healthy +")
        .check(&[Expect::Is("healthy: s64")]);
    let diagnostics = server.diagnostics(&main);

    assert!(
        diagnostics
            .iter()
            .filter(|d| d.severity == 1)
            .all(|d| d.range.start.line == 0),
        "{diagnostics:?}"
    );
}

#[test]
fn missing_type_brace_recovers_global_variables_and_operators() {
    let text = "Record :: struct {\n    field: int;\nsettings: int;\noperator == :: (a: Record, b: Record) -> bool { return true; }\nmain :: () { value := settings; }\n";
    let (mut server, main) = lean(text);
    let found = symbols(&mut server, &main);

    assert!(found.iter().any(|name| name == "settings"), "{found:?}");
    assert!(found.iter().any(|name| name == "operator=="), "{found:?}");
}

#[test]
fn explicit_block_closer_keeps_unindented_locals_in_their_scopes() {
    let text = "global := false;\nmain :: () {\nglobal := 42;\nbroken := (\nresult := global + 1;\n}\nlast :: () {}\n";
    let (mut server, main) = lean(text);

    defines(&mut server, &main, "global +", "global := 42");
}

#[test]
fn partial_single_line_control_body_does_not_consume_the_next_procedure() {
    for header in ["if true", "for 0..1", "while true", "defer"] {
        let text = format!(
            "first :: () {{ {header}\nsecond :: () {{ healthy := 42; result := healthy + 1; }}\n"
        );
        let (mut server, main) = lean(&text);
        let found = symbols(&mut server, &main);

        assert!(
            found.iter().any(|name| name == "second"),
            "{header}: {found:?}"
        );
        server
            .hover(&main, "healthy +")
            .check(&[Expect::Is("healthy: s64")]);
    }
}

#[test]
fn missing_brace_keeps_flagged_procedures_and_file_scope_markers_outside() {
    let text = "first :: () {\n    local := 42;\n#program_export \"api\"\nsecond :: () #c_call {}\n#scope_file\nstate: int;\nlast :: () {}\n";
    let (mut server, main) = lean(text);
    let found = server.document_symbols(&main);

    // `state` and `last` follow `#scope_file`, so the outline holds them in that section.
    for name in ["second", "#scope_file"] {
        assert!(found.iter().any(|sym| sym.name == name), "{found:?}");
    }

    let section = found.iter().find(|sym| sym.name == "#scope_file").unwrap();

    for name in ["state", "last"] {
        assert!(
            section.children.iter().any(|sym| sym.name == name),
            "{found:?}"
        );
    }
}

#[test]
fn different_real_instantiation_errors_at_one_source_site_are_not_discarded() {
    let text = "A :: struct {}\nB :: struct {}\nbad :: (v: $T) { result := v.missing; }\nmain :: () { a: A; b: B; bad(a); bad(b); }\n";
    let (mut server, main) = lean(text);
    let found = errors(&mut server, &main);

    for name in ["`A`", "`B`"] {
        assert!(
            found
                .iter()
                .any(|d| d.message.contains(name) && d.message.contains("missing")),
            "{name}: {found:?}"
        );
    }
}

#[test]
fn declaration_hoisting_and_context_errors_keep_independent_later_locals() {
    for damaged in ["same :: 1; same :: 2;", "push_context,defer_pop unknown;"] {
        let text = format!(
            "Context :: struct {{ state: int; }}\nmain :: () {{\n    {damaged}\n    healthy := 42;\n    result := healthy + 1;\n}}\n"
        );
        let (mut server, main) = lean(&text);

        server
            .hover(&main, "healthy +")
            .check(&[Expect::Is("healthy: s64")]);
        defines(&mut server, &main, "healthy +", "healthy :=");
        assert!(
            !errors(&mut server, &main).is_empty(),
            "{damaged}: real errors must remain"
        );
    }
}

#[test]
fn missing_semicolon_keeps_the_statement_and_blames_its_line() {
    let text = "Player :: struct { x: int; }\ndraw :: (p: *Player) {}\nmain :: () {\n    player: Player;\n    draw(*player)\n    other := 1;\n}\n";
    let (mut server, main) = lean(text);
    let call = "draw(*player)";

    defines(&mut server, &main, call, "draw ::");
    server
        .hover(&main, call)
        .check(&[Expect::Has("draw"), Expect::Lacks("expected")]);
    let diagnostics = server.diagnostics(&main);
    let missing: Vec<_> = diagnostics
        .iter()
        .filter(|d| d.message.starts_with("expected `;`"))
        .collect();

    assert_eq!(missing.len(), 1, "{diagnostics:?}");
    let close = position(text, text.find("player)\n").unwrap() + "player".len());

    assert_eq!(missing[0].range.start, close, "{diagnostics:?}");
    let tokens = server.semantic_tokens(&main);

    assert!(
        tokens
            .iter()
            .any(|t| t.position == main.position(call) && t.length == 4),
        "{tokens:?}"
    );
    let defs = server.definition(&main, "player)");

    assert_eq!(defs[0].range.start, at(text, "player:"));
}

#[test]
fn statements_before_the_first_case_are_each_reported_where_they_are() {
    let text = "main :: () {\n    if which == {\n        x := 1;\n        x += 2;\n        case 0;\n            f();\n    }\n    g();\n}\n";
    let parsed = jaic::parser::parse_file_ide(jaic::source::FileId(0), text);
    let errors: Vec<_> = parsed
        .diagnostics
        .iter()
        .map(|d| {
            (
                &text[d.span.start as usize..d.span.end as usize],
                d.message.as_str(),
            )
        })
        .collect();

    assert_eq!(
        errors,
        [
            ("x := 1;", "expected `case` in switch body, found `x`"),
            ("x += 2;", "expected `case` in switch body, found `x`"),
        ]
    );
}

#[test]
fn an_index_inside_a_broken_if_body_keeps_the_body_brace() {
    let text = "main :: () {\n    #if OS == .WINDOWS {\n        if args. == 2 {\n            x := f(args[1]);\n        }\n    } else {\n        y := 1;\n    }\n}\n";
    let parsed = jaic::parser::parse_file_ide(jaic::source::FileId(0), text);
    let errors: Vec<_> = parsed
        .diagnostics
        .iter()
        .map(|d| d.message.as_str())
        .collect();

    assert_eq!(errors, ["expected identifier after `.`, found `==`"]);
}
