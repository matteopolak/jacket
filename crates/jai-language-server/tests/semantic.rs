//! Type-checked hover and completion against the repository's stdlib.
use jai_language_server::{CompletionKind, DocumentUri, Position, Session, TextChange};
use serde_json::json;
use test_support::lsp::server::{Cursor, Diagnostic, Doc, Expect::*, Item, Server, Setup};
use test_support::lsp::{after, session, uri};

fn labels(session: &Session, at: Position) -> Vec<(String, CompletionKind, String)> {
    session
        .completion(&uri(), at)
        .unwrap()
        .items
        .into_iter()
        .map(|i| (i.label, i.kind, i.detail))
        .collect()
}

/// Each item of the completion list at `cursor`: its label, `CompletionItemKind` and detail.
fn offered(server: &mut Server, doc: &Doc, cursor: impl Cursor) -> Vec<(String, u8, String)> {
    server
        .completion(doc, cursor)
        .items
        .into_iter()
        .map(|i| (i.label, i.kind, i.detail))
        .collect()
}

fn names(server: &mut Server, doc: &Doc, cursor: impl Cursor) -> Vec<String> {
    items(server, doc, cursor)
        .into_iter()
        .map(|i| i.label)
        .collect()
}

fn items(server: &mut Server, doc: &Doc, cursor: impl Cursor) -> Vec<Item> {
    server.completion(doc, cursor).items
}

// `CompletionItemKind` on the wire.
const FUNCTION: u8 = 3;
const VARIABLE: u8 = 6;
const MODULE: u8 = 9;
const KEYWORD: u8 = 14;
const SNIPPET: u8 = 15;
const FOLDER: u8 = 19;
const ENUM_MEMBER: u8 = 20;
const STRUCT: u8 = 22;
const INSTRUCTION: u8 = 24;

const PROGRAM: &str = r#"#import "Basic";
Thing :: struct { alpha: int; beta: float; label: string; }
Mode :: enum { IDLE; RUNNING; }
helper :: (t: *Thing) -> int {
    doubled := t.alpha * 2;
    return doubled;
}
main :: () {
    counter := 5;
    thing: Thing;
    total := counter + helper(*thing);
    print("%\n", total);
}
"#;

#[test]
fn resolved_procedure_aliases_complete_as_functions_with_public_names() {
    let text = r"
worker :: (value: s32) -> s32 { return value; }
worker :: (value: string) -> string { return value; }
dispatch :: worker;
single :: (value: s64) -> s64 { return value; }
forward :: single;
main :: () {
    dispatch(cast(s32) 4);
    forward(5);

}
";
    let (mut s, main) = Setup::stdlib().open(text);
    let items = offered(&mut s, &main, "    forward(5);\n|");

    for name in ["dispatch", "forward"] {
        let item = items.iter().find(|(label, ..)| label == name).unwrap();

        assert_eq!(item.1, FUNCTION, "{item:?}");
        assert!(item.2.contains("value:"), "{item:?}");
    }
}

#[test]
fn hover_shows_types_of_locals_procedures_structs_and_members() {
    let (mut s, main) = Setup::stdlib().open(PROGRAM);

    for (cursor, expected) in [
        ("counte|r + ", Is("counter: s64")),
        (
            "helpe|r(*",
            Is("#scope_export helper :: (t: *Thing) -> int"),
        ),
        (
            "thing: Thin|g",
            StartsWith(
                "#scope_export Thing :: struct { alpha: s64; beta: float32; label: string; }",
            ),
        ),
        ("t.alph|a", Is("alpha: s64\noffset 0, size 8, align 8")),
        // Bodies nothing calls are checked too.
        ("return double|d", Is("doubled: s64")),
        ("prin|t(", StartsWith("#scope_export print :: ")),
    ] {
        s.hover(&main, cursor).check(&[expected]);
    }
}

#[test]
fn completion_offers_locals_globals_and_imports_while_typing() {
    // A half-typed statement: the text does not parse.
    let text = PROGRAM.replace("    print(\"%\\n\", total);\n", "    co\n");
    let (mut s, mut main) = Setup::stdlib().open(&text);
    let items = offered(&mut s, &main, "    co|\n");

    assert!(
        items
            .iter()
            .any(|(l, k, d)| l == "counter" && *k == VARIABLE && d == "s64"),
        "{items:?}"
    );
    let text = PROGRAM.replace("    print(\"%\\n\", total);\n", "    \n");

    s.replace(&mut main, &text);
    let items = offered(&mut s, &main, "total := counter + helper(*thing);\n    |");
    let has = |name: &str, kind: u8| items.iter().any(|(l, k, _)| l == name && *k == kind);

    assert!(has("total", VARIABLE));
    assert!(has("thing", VARIABLE));
    assert!(has("helper", FUNCTION));
    assert!(has("Thing", STRUCT));
    assert!(has("for", KEYWORD));
    // Locals of other procedures are not visible.
    assert!(!items.iter().any(|(l, ..)| l == "doubled"));

    // Nothing typed lists only the best of everything in scope; a prefix reaches the rest.
    let text = text.replace("helper(*thing);\n    \n", "helper(*thing);\n    pri\n");

    s.replace(&mut main, &text);
    let items = offered(&mut s, &main, "    pri|\n");

    assert!(
        items.iter().any(|(l, k, _)| l == "print" && *k == FUNCTION),
        "Basic's exports: {items:?}"
    );
}

#[test]
fn call_arguments_complete_stdlib_parameter_names() {
    let named = |marked: &str| {
        let (mut s, main) = Setup::stdlib().open(&marked.replacen('|', "", 1));

        s.completion(&main, marked)
            .items
            .into_iter()
            .filter(|i| i.detail.starts_with("parameter "))
            .map(|i| (i.label, i.insert.unwrap_or_default()))
            .collect::<Vec<_>>()
    };
    let program = |call: &str| format!("#import \"Basic\";\nmain :: () {{\n    {call}\n}}\n");

    for call in [
        "print(\"x\", to_standa|);",
        "print(\"x\", to_standa|",
        "print(to_standa|",
        "print(\"%\", 1, to_standa|);",
        "x: int = \"wrong\";\n    print(\"x\", to_standa|);",
        "print(\"%\", undefined_thing, to_standa|);",
        "print(\"%\", tprint(\"a\"), to_standa|);",
        "for 1..3 print(\"%\", it, to_standa|);",
        "print(\"x\",\n        to_standa|);",
    ] {
        assert_eq!(
            named(&program(call)),
            [(
                "to_standard_error".to_string(),
                "to_standard_error = ".to_string()
            )],
            "{call}"
        );
    }

    let passed = named(&program("print(\"x\", to_standard_error = true, |);"));

    assert!(
        !passed.iter().any(|(label, _)| label == "to_standard_error"),
        "{passed:?}"
    );
}

#[test]
fn completion_after_a_dot_lists_members() {
    let text = PROGRAM.replace("    print(\"%\\n\", total);\n", "    thing.\n");
    let (mut s, mut main) = Setup::stdlib().open(&text);

    assert_eq!(
        names(&mut s, &main, "    thing.|"),
        ["alpha", "beta", "label"]
    );
    let text = PROGRAM.replace("    print(\"%\\n\", total);\n", "    thing.label.co\n");

    s.replace(&mut main, &text);
    assert_eq!(names(&mut s, &main, "thing.label.co|"), ["count"]);
    let text = PROGRAM.replace("    print(\"%\\n\", total);\n", "    m := Mode.\n");

    s.replace(&mut main, &text);
    let names = names(&mut s, &main, "Mode.|\n");

    assert!(
        names.contains(&"IDLE".to_string()) && names.contains(&"RUNNING".to_string()),
        "{names:?}"
    );
}

#[test]
fn hover_works_while_another_line_is_half_typed() {
    let text = PROGRAM.replace(
        "    print(\"%\\n\", total);\n",
        "    print(\"%\\n\", total);\n    thing.\n",
    );
    let (mut s, main) = Setup::stdlib().open(&text);

    s.hover(&main, "%\\n\", tota|l").check(&[Is("total: s64")]);
}

#[test]
fn completion_after_a_hash_lists_directives() {
    let text = PROGRAM.replace("    print(\"%\\n\", total);\n", "    #ru\n");
    let (mut s, mut main) = Setup::stdlib().open(&text);

    assert_eq!(names(&mut s, &main, "#ru|"), ["#run", "#runtime_support"]);
    let text = PROGRAM.replace("    print(\"%\\n\", total);\n", "    #\n");

    s.replace(&mut main, &text);
    let items = offered(&mut s, &main, "    #|\n");

    assert!(
        items
            .iter()
            .any(|(l, k, _)| l == "#import" && *k == KEYWORD)
    );
    assert!(items.iter().any(|(l, ..)| l == "#insert"));
}

#[test]
fn definition_reaches_loaded_files_and_the_stdlib() {
    let main = concat!(
        "#import \"Basic\";\n",
        "#load \"other.jai\";\n",
        "main :: () {\n",
        "    x := twice(3);\n",
        "    print(\"%\\n\", x);\n",
        "}\n",
    );
    let mut s = Setup::stdlib().start();
    let other = s.open("other.jai", "twice :: (n: int) -> int { return n * 2; }\n");
    let doc = s.open("main.jai", main);
    let local = s.definition(&doc, "twi|ce");

    assert_eq!(local.len(), 1);
    assert_eq!(local[0].uri, other.uri());
    assert_eq!(
        (local[0].range.start.character, local[0].range.end.character),
        (0, 5)
    );
    let x = s.definition(&doc, ", x|");

    assert_eq!(x[0].uri, doc.uri());
    assert_eq!(x[0].range.start.line, 3);
    let print = s.definition(&doc, "prin|t(");

    assert_ne!(print, []);
    assert!(
        print.iter().all(|l| l.uri.contains("/stdlib/")),
        "{print:?}"
    );

    // Every overload (and alias) lands on its declared name.
    for at in &print {
        let path = DocumentUri::parse(&at.uri).unwrap();
        let source = std::fs::read_to_string(path.path()).unwrap();
        let line = source.lines().nth(at.range.start.line as usize).unwrap();

        assert!(
            line[at.range.start.character as usize..].starts_with("print"),
            "{line}"
        );
        assert!(at.range.end.character > at.range.start.character, "{line}");
    }
}

#[test]
fn completion_inside_load_and_import_strings_lists_paths_and_modules() {
    let mut s = Setup::stdlib().start();

    s.open("util/helpers.jai", "x :: 1;\n");
    s.open("other.jai", "y :: 2;\n");
    let main = s.open(
        "main.jai",
        "#import \"Bas\";\n#load \"\";\n#load \"util/h\";\n",
    );

    assert_eq!(names(&mut s, &main, "\"Bas|"), ["Base64", "Basic"]);
    assert_eq!(names(&mut s, &main, "#load \"|\""), ["other.jai", "util/"]);
    assert_eq!(names(&mut s, &main, "util/h|"), ["helpers.jai"]);
}

#[test]
fn import_completion_offers_the_extension_modules_by_their_path() {
    let (mut s, main) = Setup::stdlib().open("#import \"Ext\";\n#import \"Extensions/Uu\";\n");

    assert_eq!(
        offered(&mut s, &main, "\"Ext|\""),
        [(
            "Extensions".to_string(),
            FOLDER,
            "jaic extension modules (not part of the base library)".to_string()
        )]
    );
    assert_eq!(
        offered(&mut s, &main, "Extensions/Uu|"),
        [(
            "Uuid".to_string(),
            MODULE,
            "jaic extension module".to_string()
        )]
    );
}

#[test]
fn type_error_in_an_unused_procedure_is_published() {
    let text = "#import \"Basic\";\nunused :: () {\n    x: int = \"text\";\n}\nmain :: () {}\n";
    let checks = |s: &mut Server, doc: &Doc| -> Vec<Diagnostic> {
        s.diagnostics(doc)
            .into_iter()
            .filter(|d| d.code == "check")
            .collect()
    };
    let (mut s, mut main) = Setup::stdlib().open(text);
    let mut found = checks(&mut s, &main);

    // A client is also sent a hint (severity 4) at each related place.
    found.retain(|d| d.severity != 4);

    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].message.contains("type mismatch"), "{found:?}");
    assert_eq!(
        found[0].range.start,
        // The value that does not fit, not the start of the declaration.
        Position {
            line: 2,
            character: 13
        }
    );

    s.replace(&mut main, &text.replace("\"text\"", "3"));
    assert_eq!(checks(&mut s, &main), []);
}

const LAYOUT: &str = r"#scope_export Pair :: struct { a: u8; b: s32; }
Wide :: struct #align 16 { x: s32; }
Packed :: struct { a32: u32; b64: u64 #align 4; }
Number :: union { i: s64; f: float32; }
Pixel :: struct {
    r, g, b, a: u8;
    #overlay(r) rgba: u32;
    after: u16;
}
Split :: struct {
    lo: u32;
    hi: u32;
    #place lo;
    whole: u64 #align 4;
}
Color :: struct {
    tag: u16;
    union {
        word: u32;
        struct { lo16: u16; hi16: u16; }
    }
}
Entity :: struct { id: u32; }
Player :: struct { #as using entity: Entity; health: float32; pos: [2] float64; }
Node :: struct (T: Type) { value: T; next: *Node(T); }
Small :: enum u8 { A; B; }
Quad :: [4] u16;
main :: () {
    p: Player;
    h := p.id;
    w := p.health;
    n: Node(u8);
    q: Quad;
    s := Small.A;
    count := 3;
    c: Color;
    c.hi16 = 1;
}
";

/// The memory layout line of the hover at `cursor` in `LAYOUT` (after the declaration).
fn layout_of(s: &mut Server, doc: &Doc, cursor: &str) -> Option<String> {
    let text = s.hover(doc, cursor).text;
    let (_, line) = text.rsplit_once('\n')?;

    (line.starts_with("size ") || line.starts_with("offset ")).then(|| line.to_owned())
}

#[test]
fn hovers_show_the_compilers_memory_layout() {
    let (mut s, main) = Setup::stdlib().open(LAYOUT);
    let s = &mut s;

    // A struct and its padding, at the definition and at a use.
    assert_eq!(
        s.hover(&main, "Pair ::").text,
        "#scope_export Pair :: struct { a: u8; b: s32; }\nsize 8, align 4 (3 bytes of padding)"
    );
    assert_eq!(
        layout_of(s, &main, "b: s32").as_deref(),
        Some("offset 4, size 4, align 4 (3 bytes of padding before)")
    );
    assert_eq!(
        layout_of(s, &main, "{ |a: u8").as_deref(),
        Some("offset 0, size 1, align 1")
    );
    // `#align` on a struct and on a member (which may lower the alignment).
    assert_eq!(
        layout_of(s, &main, "Wide ::").as_deref(),
        Some("size 16, align 16 (12 bytes of padding)")
    );
    assert_eq!(
        layout_of(s, &main, "Packed ::").as_deref(),
        Some("size 12, align 4")
    );
    assert_eq!(
        layout_of(s, &main, "b64").as_deref(),
        Some("offset 4, size 8, align 4")
    );
    // A union's members all start at 0.
    assert_eq!(
        layout_of(s, &main, "Number ::").as_deref(),
        Some("size 8, align 8")
    );
    assert_eq!(
        layout_of(s, &main, "f: float32").as_deref(),
        Some("offset 0, size 4, align 4")
    );
    // `#overlay` shares a member's storage; `#place` moves back to one.
    assert_eq!(
        layout_of(s, &main, "rgba").as_deref(),
        Some("offset 0, size 4, align 4")
    );
    assert_eq!(
        layout_of(s, &main, "after").as_deref(),
        Some("offset 4, size 2, align 2")
    );
    assert_eq!(
        layout_of(s, &main, "Pixel ::").as_deref(),
        Some("size 8, align 4 (2 bytes of padding)")
    );
    assert_eq!(
        layout_of(s, &main, "whole").as_deref(),
        Some("offset 0, size 8, align 4")
    );
    assert_eq!(
        layout_of(s, &main, "Split ::").as_deref(),
        Some("size 8, align 4")
    );
    // Members of anonymous unions and structs: offsets in the struct that holds them.
    assert_eq!(
        layout_of(s, &main, "Color ::").as_deref(),
        Some("size 8, align 4 (2 bytes of padding)")
    );
    assert_eq!(
        layout_of(s, &main, "word").as_deref(),
        Some("offset 4, size 4, align 4")
    );
    assert_eq!(
        layout_of(s, &main, "|hi16: u16").as_deref(),
        Some("offset 6, size 2, align 2")
    );
    assert_eq!(
        layout_of(s, &main, "c.|hi16").as_deref(),
        Some("offset 6, size 2, align 2")
    );
    // `#as using`: a member reached through it is at its offset in the outer struct.
    assert_eq!(
        layout_of(s, &main, "Player ::").as_deref(),
        Some("size 24, align 8")
    );
    assert_eq!(
        s.hover(&main, "id;").text,
        "id: u32\noffset 0, size 4, align 4"
    );
    assert_eq!(
        layout_of(s, &main, "health;").as_deref(),
        Some("offset 4, size 4, align 4")
    );
    // Variables of aggregate types show their type's size; scalars do not.
    assert_eq!(
        s.hover(&main, "p: Player").text,
        "p: Player {\n    entity: Entity;\n    health: float32;\n    pos: [2] float64;\n}\nsize 24, align 8"
    );
    assert_eq!(layout_of(s, &main, "count"), None);
    assert_eq!(layout_of(s, &main, "s :="), None);
    // A polymorphic struct: an instance has a layout, the definition does not.
    assert_eq!(
        s.hover(&main, "Node(u8)").text,
        "#scope_export Node(u8) :: struct { value: u8; next: *Node(u8); }\nsize 16, align 8 (7 bytes of padding)"
    );
    assert_eq!(layout_of(s, &main, "Node ::"), None);
    assert_eq!(layout_of(s, &main, "value: T"), None);
    // An enum with an explicit base, a fixed array alias.
    assert_eq!(
        layout_of(s, &main, "Small ::").as_deref(),
        Some("size 1, align 1")
    );
    assert_eq!(
        s.hover(&main, "Quad ::").text,
        "#scope_export Quad :: [4] u16\nsize 8, align 2"
    );
    assert_eq!(
        layout_of(s, &main, "q: Quad").as_deref(),
        Some("size 8, align 2")
    );
}

#[test]
fn layout_hovers_are_markdown_paragraphs() {
    let (mut s, main) = Setup::stdlib()
        .capabilities(json!({ "textDocument": { "hover": { "contentFormat": ["markdown"] } } }))
        .open(LAYOUT);

    s.hover(&main, "Pair ::").check(&[Is(
        "```jai\n#scope_export Pair :: struct { a: u8; b: s32; }\n```\n\nsize 8, align 4 (3 bytes of padding)",
    )]);
}

// `#asm` blocks

const ASM: &str = r#"#import "Basic";
main :: () {
    total: s64 = 10;
    LIMIT :: 4;
    data: [8] s32;
    p := data.data;
    #asm AVX2 {
        acc: gpr;
        v: vec;
        mov acc, total;
        vpaddd.y w:, v, [p];
        ADD_HERE
    }
    print("%\n", total);
}
"#;

/// A server with [`ASM`] open, `statement` in its `#asm` block.
fn asm_session(statement: &str) -> (Server, Doc) {
    Setup::stdlib().open(&ASM.replace("ADD_HERE", statement))
}

fn replace_text(s: &mut Session, version: i32, text: &str) {
    s.change(
        &uri(),
        version,
        &[TextChange {
            range: None,
            range_length: None,
            text: text.into(),
        }],
    )
    .unwrap();
}

#[test]
fn asm_mnemonic_completion_filters_the_compilers_instruction_table() {
    let (mut s, main) = asm_session("vpad");
    let found = items(&mut s, &main, "vpad|dd.y");

    assert!(!found.is_empty());
    assert!(
        found.iter().all(|i| i.label.starts_with("vpad")),
        "{found:?}"
    );
    let vpaddd = found.iter().find(|i| i.label == "vpaddd").expect("vpaddd");

    assert_eq!(vpaddd.kind, INSTRUCTION);
    assert_eq!(vpaddd.detail, "vpaddd dst: vec, a: vec, b: vec/mem (AVX2)");
    let doc = vpaddd.documentation.as_deref().unwrap();

    assert!(
        doc.starts_with("Add packed dwords, wrapping on overflow."),
        "{doc}"
    );
    assert!(doc.contains("Requires `AVX2`"), "{doc}");
    assert!(found.iter().any(|i| i.label == "vpaddsw"));

    // Every item is something the compiler accepts.
    for item in &found {
        assert!(
            jaic::sema::asm_catalog::is_supported(&item.label),
            "{}",
            item.label
        );
    }

    let (mut s, main) = asm_session("sha");

    assert!(names(&mut s, &main, "        sha|").contains(&"sha256rnds2".to_string()));
    let (mut s, main) = asm_session("kandn");

    assert_eq!(
        names(&mut s, &main, "kandn|"),
        ["kandnb", "kandnd", "kandnq", "kandnw"]
    );
}

#[test]
fn an_arm64_asm_block_completes_arm64_instructions_only() {
    let (mut s, main) =
        Setup::stdlib().open("main :: () {\n    x := 1;\n    #asm ARM64 {\n        cs\n    }\n}\n");

    assert_eq!(
        names(&mut s, &main, "        cs|"),
        ["csel", "cset", "csetm", "csinc", "csinv", "csneg"]
    );
}

#[test]
fn asm_operand_completion_offers_registers_and_jai_variables() {
    let (mut s, main) = asm_session("add acc, ");
    let found = items(&mut s, &main, "add acc, |");
    let has = |name: &str| found.iter().find(|i| i.label == name);

    assert_eq!(has("acc").unwrap().detail, "gpr register (#asm)");
    assert_eq!(has("v").unwrap().detail, "vec register (#asm)");
    // `w:` was declared inline as the destination of a vector instruction.
    assert_eq!(has("w").unwrap().detail, "vec register (#asm)");
    assert_eq!(has("total").unwrap().kind, VARIABLE);
    assert!(has("p").is_some(), "{found:?}");
    assert!(has("LIMIT").is_some(), "{found:?}");
    // Procedures are not operands; neither are instructions.
    assert!(has("print").is_none() && has("add").is_none(), "{found:?}");
    let (mut s, main) = asm_session("add acc, to");

    assert_eq!(names(&mut s, &main, "mov acc, to|tal"), ["total"]);
}

#[test]
fn asm_operands_complete_the_members_of_a_jai_value() {
    let (mut s, main) = Setup::stdlib().open("Pair :: struct { first: *u8; second: *u8; }\n\nmain :: () {\n    lanes: [4] u32;\n    pair: Pair;\n    #asm {\n        movdqu [lanes.data], v:;\n        movdqu v, [pair.sec\n    }\n}\n");

    assert_eq!(names(&mut s, &main, "[lanes.|"), ["count", "data"]);
    assert!(names(&mut s, &main, "[pair.sec|").contains(&"second".to_string()));
}

#[test]
fn asm_declarations_classes_pins_and_features_complete() {
    let (mut s, main) = asm_session("k: o");

    assert_eq!(names(&mut s, &main, "k: o|"), ["omr"]);
    let (mut s, main) = asm_session("t: gpr === r1");
    let pins = names(&mut s, &main, "=== r1|");

    assert!(pins.contains(&"r12".to_string()) && pins.iter().all(|l| l.starts_with("r1")));
    // At the start of a statement: declaration snippets alongside the instructions.
    let (mut s, main) = asm_session("");
    let found = items(&mut s, &main, "[p];\n        |");
    let decl = found
        .iter()
        .find(|i| i.label == "name: vec")
        .expect("vec declaration");

    assert_eq!(decl.kind, SNIPPET);
    assert_eq!(decl.insert.as_deref(), Some("${1:name}: vec;"));
    let (mut s, main) = Setup::stdlib().open(
        &ASM.replace("#asm AVX2 {", "#asm AVX51 {")
            .replace("ADD_HERE", ""),
    );
    let features = names(&mut s, &main, "AVX51|");

    assert!(features.contains(&"AVX512F".to_string()), "{features:?}");
    assert!(features.iter().all(|l| l.starts_with("AVX51")));
}

#[test]
fn asm_hover_shows_the_instruction_and_register_classes() {
    let (mut s, main) = asm_session("");
    let shown = s.hover(&main, "vpad|dd");

    shown.check(&[
        StartsWith("vpaddd dst: vec, a: vec, b: vec/mem\n"),
        Has("Add packed dwords"),
        Has("Requires AVX2"),
    ]);
    s.hover(&main, "mov ac|c")
        .check(&[StartsWith("acc: gpr\n")]);
    s.hover(&main, "w:, |v").check(&[StartsWith("v: vec\n")]);
}

#[test]
fn asm_signature_help_lists_operand_forms() {
    let (mut s, main) = asm_session("vpaddd w, v, ");
    let help = s
        .signature_help(&main, "vpaddd w, v, |")
        .expect("signature help");

    assert_eq!(
        help.signatures[0].label,
        "vpaddd dst: vec, a: vec, b: vec/mem"
    );
    assert_eq!(help.signatures[0].parameters[2], "b: vec/mem");
    assert_eq!((help.active_signature, help.active_parameter), (0, 2));
}

#[test]
fn asm_completion_works_in_an_unterminated_block() {
    let (mut s, mut main) = Setup::stdlib()
        .open("main :: () {\n    total: s64 = 1;\n    #asm {\n        x: gpr;\n        ad\n}\n");
    let found = names(&mut s, &main, "        ad|");

    assert!(found.contains(&"add".to_string()), "{found:?}");
    assert!(found.contains(&"adcx".to_string()), "{found:?}");
    // Nothing closes the block or the procedure.
    s.replace(
        &mut main,
        "main :: () {\n    total: s64 = 1;\n    #asm {\n        x: gpr;\n        add x, ",
    );
    let found = names(&mut s, &main, "add x, |");

    assert!(found.contains(&"x".to_string()), "{found:?}");
    assert!(found.contains(&"total".to_string()), "{found:?}");
}

#[test]
fn asm_completion_works_after_a_bare_unterminated_open_brace() {
    let (mut s, mut main) = Setup::stdlib().open("main :: () {\n    #asm {");
    let found = items(&mut s, &main, "#asm {|");

    assert!(
        found.iter().any(|i| i.label == "add"),
        "{:?}",
        found.iter().map(|i| &i.label).collect::<Vec<_>>()
    );
    assert!(found.iter().any(|i| i.kind == SNIPPET));
    // A comment holding the directive is not a block.
    s.replace(&mut main, "main :: () {\n    // #asm {\n    ad");
    let found = items(&mut s, &main, "    ad|");

    assert!(found.iter().all(|i| i.kind != INSTRUCTION));
}

#[test]
fn asm_items_are_not_offered_outside_asm_blocks() {
    let (mut s, mut main) = asm_session("");
    let text = ASM
        .replace("ADD_HERE", "")
        .replace("    print(", "    vpad\n    print(");

    s.replace(&mut main, &text);
    let found = items(&mut s, &main, "    vpad|\n");

    assert!(found.iter().all(|i| i.kind != INSTRUCTION), "{found:?}");
    let found = items(&mut s, &main, "    pri|nt");

    assert!(found.iter().any(|i| i.label == "print"));
    assert!(found.iter().all(|i| i.kind != INSTRUCTION));
}

#[test]
fn definition_of_an_overloaded_call_picks_the_resolved_overload() {
    let text = "\
area :: (r: float) -> float { return r * r; }
area :: (w: int, h: int) -> int { return w * h; }
main :: () {
    a := area(2.0);
    b := area(2, 3);
    c := area(\"x\");
}
";
    let (mut s, main) = Setup::stdlib().open(text);
    let mut line = |cursor: &str| -> Vec<u32> {
        s.definition(&main, cursor)
            .iter()
            .map(|l| l.range.start.line)
            .collect()
    };

    assert_eq!(line("ar|ea(2.0"), [0]);
    assert_eq!(line("ar|ea(2, 3"), [1]);
    // No overload fits: the whole set.
    let mut both = line("ar|ea(\"x");

    both.sort_unstable();
    assert_eq!(both, [0, 1]);
}

#[test]
fn inferred_enum_members_are_completed_from_the_expected_type() {
    // One scenario per procedure: a broken line is blanked, and an error in a body hides
    // the rest of that body.
    let text = "\
Color :: enum { RED; GREEN; BLUE; }
Shape :: enum { ROUND; SQUARE; }
paint :: (shade: Color, shape: Shape) {}
declared :: () {
    d: Color = .;
}
argument :: () {
    paint(.);
}
second :: () {
    paint(.RED, .SQ);
}
compare :: (c: Color) {
    if c == . {
    }
}
cases :: (c: Color) {
    if c == {
        case .;
    }
}
assign :: () {
    d: Color;
    d = .G;
}
";
    let (mut s, main) = Setup::stdlib().open(text);
    let colors = ["BLUE", "GREEN", "RED"];

    assert_eq!(names(&mut s, &main, "d: Color = .|"), colors);
    assert_eq!(names(&mut s, &main, "paint(.|)"), colors);
    // The second parameter is a different enum.
    assert_eq!(names(&mut s, &main, ".RED, .SQ|"), ["SQUARE"]);
    assert_eq!(names(&mut s, &main, "c == .|"), colors);
    assert_eq!(names(&mut s, &main, "case .|"), colors);
    assert_eq!(names(&mut s, &main, "d = .G|"), ["GREEN"]);
    let kinds = offered(&mut s, &main, "d: Color = .|");

    assert!(kinds.iter().all(|k| k.1 == ENUM_MEMBER));
}

/// The operand of a cast that has no type of its own takes the cast's type, whether the name is
/// being typed or is already written.
#[test]
fn inferred_enum_members_are_completed_under_a_cast() {
    let text = "\
Dir :: enum { NORTH; EAST; WEST; }
typing :: () {
    d := cast(Dir) .;
}
written :: () {
    d := cast(Dir) .WEST;
}
";
    let (mut s, main) = Setup::stdlib().open(text);
    let dirs = ["EAST", "NORTH", "WEST"];

    assert_eq!(names(&mut s, &main, "cast(Dir) .|;"), dirs);
    assert_eq!(names(&mut s, &main, "cast(Dir) .WEST|"), ["WEST"]);
}

const MEMBERS: &str =
    "Point :: struct { x: int; y: int; }\nmain :: () {\n    p: Point;\n    p.x = 1;\n}\n";

/// Typing `p.` breaks the parse; completion is answered from the last compile that checked
/// instead of compiling the broken text, and edits above the cursor compile again.
#[test]
fn completion_while_typing_reuses_the_last_good_compile() {
    let mut s = session();

    s.open(uri(), 1, MEMBERS.into()).unwrap();
    s.diagnostics(&uri()).unwrap();
    let (compiled, _) = s.compile_counts();
    let typing = MEMBERS.replace("    p.x = 1;\n", "    p.\n");

    replace_text(&mut s, 2, &typing);
    let items = labels(&s, after(&typing, "    p.", 0, 0));
    let names: Vec<&str> = items.iter().map(|(l, ..)| l.as_str()).collect();

    assert_eq!(names, ["x", "y"], "{names:?}");
    assert_eq!(s.compile_counts().0, compiled, "no compile for completion");
    // More letters of the word: still the same compile.
    let typing = MEMBERS.replace("    p.x = 1;\n", "    p.y\n");

    replace_text(&mut s, 3, &typing);
    let items = labels(&s, after(&typing, "    p.y", 0, 0));

    assert_eq!(items.len(), 1);
    assert_eq!(s.compile_counts().0, compiled);
    // An edit before the cursor changes what the old compile knew: the struct is declared again
    // in it, beside the statement that is half typed, and it still answers.
    let edited = typing.replace(
        "Point :: struct { x: int; y: int; }",
        "Point :: struct { x: int; y: int; z: int; }",
    );

    replace_text(&mut s, 4, &edited);
    let items = labels(&s, after(&edited, "    p.", 0, 0));

    assert_eq!(items.len(), 3, "{items:?}");
    assert_eq!(s.compile_counts().0, compiled);
}

/// Compiles are hundreds of MiB for a large program: only the newest that checked and the newest
/// of all stay alive, however many edits there are. Text that parses checks, and the compile of
/// it answers everything an older compile of the same program can, so that one goes at once.
#[test]
fn old_compiles_are_dropped() {
    let mut s = session();

    s.open(uri(), 1, MEMBERS.into()).unwrap();

    // Edits no compile takes in place: a polymorphic struct is never replaced in one.
    for version in 2..10 {
        let text = format!("{MEMBERS}V :: struct (n := {version}) {{}}\n");

        replace_text(&mut s, version, &text);
        s.diagnostics(&uri()).unwrap();
        s.hover(&uri(), after(&text, "p.x", 0, 0)).unwrap();
    }

    let (compiled, alive) = s.compile_counts();

    assert!(compiled >= 8, "{compiled}");
    assert_eq!(alive, 1, "an older compile of the same program stays alive");
}

#[test]
fn hover_shows_float32_for_locals_declared_from_float_constants() {
    const SOURCE: &str = r#"#import "Basic";
main :: () {
    wide := 2.5;
    narrow := 1.5;
    takes_float32(narrow);
    print("%\n", wide);
}
takes_float32 :: (x: float32) {}
"#;

    let (mut s, main) = Setup::stdlib().open(SOURCE);

    s.hover(&main, "\"%\\n\", wid|e")
        .check(&[Is("wide: float32")]);
    s.hover(&main, "takes_float32(narro|w")
        .check(&[Is("narrow: float32")]);
}

#[test]
fn hover_covers_the_cases_a_constant_switch_does_not_take() {
    const SWITCH: &str = r#"#import "Basic";
Mode :: enum { A; B; }
M :: Mode.A;
main :: () {
    if #complete M == {
        case .A; first := 1; print("%\n", first);
        case .B; second := 2.5; print("%\n", second);
    }
}
"#;

    let (mut s, main) = Setup::stdlib().open(SWITCH);

    s.hover(&main, "fi|rst := ").check(&[Is("first: s64")]);
    s.hover(&main, "se|cond := ")
        .check(&[Is("second: float32")]);
    s.hover(&main, "\"%\\n\", secon|d")
        .check(&[Is("second: float32")]);
}
