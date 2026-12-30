//! Type-checked hover and completion against the repository's stdlib.
use jai_language_server::{
    CompletionItem, CompletionKind, DocumentUri, Position, Session, TextChange,
};
use test_support::lsp::{after, file_uri, position, session, uri};

fn labels(session: &Session, at: Position) -> Vec<(String, CompletionKind, String)> {
    session
        .completion(&uri(), at)
        .unwrap()
        .items
        .into_iter()
        .map(|i| (i.label, i.kind, i.detail))
        .collect()
}

fn hover(session: &Session, at: Position) -> String {
    session
        .hover(&uri(), at)
        .unwrap()
        .expect("hover")
        .contents
        .value
}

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
    let mut s = session();

    s.open(uri(), 1, text.into()).unwrap();
    let items = labels(&s, after(text, "    forward(5);\n", 0, 0));

    for name in ["dispatch", "forward"] {
        let item = items.iter().find(|(label, ..)| label == name).unwrap();

        assert_eq!(item.1, CompletionKind::Function, "{item:?}");
        assert!(item.2.contains("value:"), "{item:?}");
    }
}

#[test]
fn hover_shows_types_of_locals_procedures_structs_and_members() {
    let mut s = session();

    s.open(uri(), 1, PROGRAM.into()).unwrap();
    assert_eq!(
        hover(&s, after(PROGRAM, "counter + ", 0, 4)),
        "counter: s64"
    );
    assert_eq!(
        hover(&s, after(PROGRAM, "helper(*", 0, 3)),
        "#scope_export helper :: (t: *Thing) -> int"
    );
    assert!(hover(&s, after(PROGRAM, "thing: Thing", 0, 1)).starts_with(
        "#scope_export Thing :: struct { alpha: s64; beta: float32; label: string; }"
    ),);
    assert_eq!(
        hover(&s, after(PROGRAM, "t.alpha", 0, 1)),
        "alpha: s64\noffset 0, size 8, align 8"
    );
    // Bodies nothing calls are checked too.
    assert_eq!(
        hover(&s, after(PROGRAM, "return doubled", 0, 1)),
        "doubled: s64"
    );
    assert!(hover(&s, after(PROGRAM, "print(", 0, 2)).starts_with("#scope_export print :: "));
}

#[test]
fn completion_offers_locals_globals_and_imports_while_typing() {
    let mut s = session();
    // A half-typed statement: the text does not parse.
    let text = PROGRAM.replace("    print(\"%\\n\", total);\n", "    co\n");

    s.open(uri(), 1, text.clone()).unwrap();
    let items = labels(&s, after(&text, "    co\n", 0, 1));

    assert!(
        items
            .iter()
            .any(|(l, k, d)| l == "counter" && *k == CompletionKind::Variable && d == "s64"),
        "{items:?}"
    );
    let text = PROGRAM.replace("    print(\"%\\n\", total);\n", "    \n");

    s.change(
        &uri(),
        2,
        &[TextChange {
            range: None,
            range_length: None,
            text: text.clone(),
        }],
    )
    .unwrap();
    let items = labels(
        &s,
        after(&text, "total := counter + helper(*thing);\n    ", 0, 0),
    );
    let has =
        |name: &str, kind: CompletionKind| items.iter().any(|(l, k, _)| l == name && *k == kind);

    assert!(has("total", CompletionKind::Variable));
    assert!(has("thing", CompletionKind::Variable));
    assert!(has("helper", CompletionKind::Function));
    assert!(has("Thing", CompletionKind::Struct));
    assert!(has("for", CompletionKind::Keyword));
    // Locals of other procedures are not visible.
    assert!(!items.iter().any(|(l, ..)| l == "doubled"));

    // Nothing typed lists only the best of everything in scope; a prefix reaches the rest.
    let text = text.replace("helper(*thing);\n    \n", "helper(*thing);\n    pri\n");

    s.change(
        &uri(),
        3,
        &[TextChange {
            range: None,
            range_length: None,
            text: text.clone(),
        }],
    )
    .unwrap();
    let items = labels(&s, after(&text, "    pri\n", 0, 1));

    assert!(
        items
            .iter()
            .any(|(l, k, _)| l == "print" && *k == CompletionKind::Function),
        "Basic's exports: {items:?}"
    );
}

#[test]
fn call_arguments_complete_stdlib_parameter_names() {
    let named = |text: &str| {
        let mut s = session();
        let byte = text.find('|').unwrap();
        let text = text.replacen('|', "", 1);

        s.open(uri(), 1, text.clone()).unwrap();
        let at = position(&text, byte);

        s.completion(&uri(), at)
            .unwrap()
            .items
            .into_iter()
            .filter(|i| i.detail.starts_with("parameter "))
            .map(|i| (i.label, i.insert_text.unwrap_or_default()))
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
    let mut s = session();
    let text = PROGRAM.replace("    print(\"%\\n\", total);\n", "    thing.\n");

    s.open(uri(), 1, text.clone()).unwrap();
    let items = labels(&s, after(&text, "    thing.", 0, 0));
    let names: Vec<&str> = items.iter().map(|(l, ..)| l.as_str()).collect();

    assert_eq!(names, ["alpha", "beta", "label"], "{items:?}");
    let text = PROGRAM.replace("    print(\"%\\n\", total);\n", "    thing.label.co\n");

    s.change(
        &uri(),
        2,
        &[TextChange {
            range: None,
            range_length: None,
            text: text.clone(),
        }],
    )
    .unwrap();
    let items = labels(&s, after(&text, "thing.label.co", 0, 0));

    assert_eq!(
        items.iter().map(|(l, ..)| l.as_str()).collect::<Vec<_>>(),
        ["count"]
    );
    let text = PROGRAM.replace("    print(\"%\\n\", total);\n", "    m := Mode.\n");

    s.change(
        &uri(),
        3,
        &[TextChange {
            range: None,
            range_length: None,
            text: text.clone(),
        }],
    )
    .unwrap();
    let items = labels(&s, after(&text, "Mode.", 0, 0));
    let names: Vec<&str> = items.iter().map(|(l, ..)| l.as_str()).collect();

    assert!(
        names.contains(&"IDLE") && names.contains(&"RUNNING"),
        "{items:?}"
    );
}

#[test]
fn hover_works_while_another_line_is_half_typed() {
    let mut s = session();
    let text = PROGRAM.replace(
        "    print(\"%\\n\", total);\n",
        "    print(\"%\\n\", total);\n    thing.\n",
    );

    s.open(uri(), 1, text.clone()).unwrap();
    assert_eq!(hover(&s, after(&text, "%\\n\", total", 0, 1)), "total: s64");
}

#[test]
fn completion_after_a_hash_lists_directives() {
    let mut s = session();
    let text = PROGRAM.replace("    print(\"%\\n\", total);\n", "    #ru\n");

    s.open(uri(), 1, text.clone()).unwrap();
    let items = labels(&s, after(&text, "#ru", 0, 0));

    assert_eq!(
        items.iter().map(|(l, ..)| l.as_str()).collect::<Vec<_>>(),
        ["#run", "#runtime_support"]
    );
    let text = PROGRAM.replace("    print(\"%\\n\", total);\n", "    #\n");

    s.change(
        &uri(),
        2,
        &[TextChange {
            range: None,
            range_length: None,
            text: text.clone(),
        }],
    )
    .unwrap();
    let items = labels(&s, after(&text, "    #", 0, 0));

    assert!(
        items
            .iter()
            .any(|(l, k, _)| l == "#import" && *k == CompletionKind::Keyword)
    );
    assert!(items.iter().any(|(l, ..)| l == "#insert"));
}

#[test]
fn definition_reaches_loaded_files_and_the_stdlib() {
    let mut s = session();
    let other = file_uri("/lsp-test/other.jai");
    let main = concat!(
        "#import \"Basic\";\n",
        "#load \"other.jai\";\n",
        "main :: () {\n",
        "    x := twice(3);\n",
        "    print(\"%\\n\", x);\n",
        "}\n",
    );

    s.open(
        other.clone(),
        1,
        "twice :: (n: int) -> int { return n * 2; }\n".into(),
    )
    .unwrap();
    s.open(uri(), 1, main.into()).unwrap();
    let local = s.definition(&uri(), after(main, "twice", 0, 2)).unwrap();

    assert_eq!(local.len(), 1);
    assert_eq!(local[0].uri, other.as_str());
    assert_eq!(
        (local[0].range.start.character, local[0].range.end.character),
        (0, 5)
    );
    let x = s.definition(&uri(), after(main, ", x", 0, 0)).unwrap();

    assert_eq!(x[0].uri, uri().as_str());
    assert_eq!(x[0].range.start.line, 3);
    let print = s.definition(&uri(), after(main, "print", 0, 1)).unwrap();

    assert_ne!(print, [] as [jai_language_server::Location; 0]);
    assert!(
        print.iter().all(|l| l.uri.contains("/stdlib/")),
        "{print:?}"
    );

    // Every overload (and alias) lands on its declared name.
    for at in &print {
        let source = s.source(&DocumentUri::parse(&at.uri).unwrap()).unwrap();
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
    let mut s = session();
    let helper = file_uri("/lsp-test/util/helpers.jai");
    let local = file_uri("/lsp-test/other.jai");

    s.open(helper, 1, "x :: 1;\n".into()).unwrap();
    s.open(local, 1, "y :: 2;\n".into()).unwrap();
    let text = "#import \"Bas\";\n#load \"\";\n#load \"util/h\";\n";

    s.open(uri(), 1, text.into()).unwrap();
    let names = |at| -> Vec<String> { labels(&s, at).into_iter().map(|l| l.0).collect() };

    assert_eq!(names(after(text, "\"Bas", 0, 0)), ["Base64", "Basic"]);
    assert_eq!(names(after(text, "#load \"", 0, 0)), ["other.jai", "util/"]);
    assert_eq!(names(after(text, "util/h", 0, 0)), ["helpers.jai"]);
}

#[test]
fn import_completion_offers_the_extension_modules_by_their_path() {
    let mut s = session();
    let text = "#import \"Ext\";\n#import \"Extensions/Uu\";\n";

    s.open(uri(), 1, text.into()).unwrap();
    assert_eq!(
        labels(&s, after(text, "\"Ext", 0, 0)),
        [(
            "Extensions".to_string(),
            CompletionKind::Folder,
            "jaic extension modules (not part of the base library)".to_string()
        )]
    );
    assert_eq!(
        labels(&s, after(text, "Extensions/Uu", 0, 0)),
        [(
            "Uuid".to_string(),
            CompletionKind::Module,
            "jaic extension module".to_string()
        )]
    );
}

/// The type checker's error is published, also for a procedure nothing calls (the program's
/// own code is checked whether or not it is used), at the offending code; fixed, it goes away.
#[test]
fn type_error_in_an_unused_procedure_is_published() {
    let text = "#import \"Basic\";\nunused :: () {\n    x: int = \"text\";\n}\nmain :: () {}\n";
    let checks = |s: &Session| -> Vec<jai_language_server::Diagnostic> {
        s.diagnostics(&uri())
            .unwrap()
            .into_iter()
            .filter(|d| d.code == jai_language_server::DiagnosticCode::Check)
            .collect()
    };
    let mut s = session();

    s.open(uri(), 1, text.into()).unwrap();
    let found = checks(&s);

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
    let fixed = TextChange {
        range: None,
        range_length: None,
        text: text.replace("\"text\"", "3"),
    };

    s.change(&uri(), 2, &[fixed]).unwrap();
    assert_eq!(checks(&s), [] as [jai_language_server::Diagnostic; 0]);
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

/// The hover at the `n`th `marker` (its first character) in `LAYOUT`.
fn layout_hover(s: &Session, marker: &str, n: usize) -> String {
    hover(s, after(LAYOUT, marker, n, marker.len()))
}

/// The memory layout line of a hover (after the declaration).
fn layout_of(s: &Session, marker: &str, n: usize) -> Option<String> {
    let text = layout_hover(s, marker, n);
    let (_, line) = text.rsplit_once('\n')?;

    (line.starts_with("size ") || line.starts_with("offset ")).then(|| line.to_owned())
}

#[test]
fn hovers_show_the_compilers_memory_layout() {
    let mut s = session();

    s.open(uri(), 1, LAYOUT.into()).unwrap();
    let layout = |marker: &str, n: usize| layout_of(&s, marker, n);

    // A struct and its padding, at the definition and at a use.
    assert_eq!(
        layout_hover(&s, "Pair ::", 0),
        "#scope_export Pair :: struct { a: u8; b: s32; }\nsize 8, align 4 (3 bytes of padding)"
    );
    assert_eq!(
        layout("b: s32", 0).as_deref(),
        Some("offset 4, size 4, align 4 (3 bytes of padding before)")
    );
    assert_eq!(
        layout("a: u8", 0).as_deref(),
        Some("offset 0, size 1, align 1")
    );
    // `#align` on a struct and on a member (which may lower the alignment).
    assert_eq!(
        layout("Wide ::", 0).as_deref(),
        Some("size 16, align 16 (12 bytes of padding)")
    );
    assert_eq!(layout("Packed ::", 0).as_deref(), Some("size 12, align 4"));
    assert_eq!(
        layout("b64", 0).as_deref(),
        Some("offset 4, size 8, align 4")
    );
    // A union's members all start at 0.
    assert_eq!(layout("Number ::", 0).as_deref(), Some("size 8, align 8"));
    assert_eq!(
        layout("f: float32", 0).as_deref(),
        Some("offset 0, size 4, align 4")
    );
    // `#overlay` shares a member's storage; `#place` moves back to one.
    assert_eq!(
        layout("rgba", 0).as_deref(),
        Some("offset 0, size 4, align 4")
    );
    assert_eq!(
        layout("after", 0).as_deref(),
        Some("offset 4, size 2, align 2")
    );
    assert_eq!(
        layout("Pixel ::", 0).as_deref(),
        Some("size 8, align 4 (2 bytes of padding)")
    );
    assert_eq!(
        layout("whole", 0).as_deref(),
        Some("offset 0, size 8, align 4")
    );
    assert_eq!(layout("Split ::", 0).as_deref(), Some("size 8, align 4"));
    // Members of anonymous unions and structs: offsets in the struct that holds them.
    assert_eq!(
        layout("Color ::", 0).as_deref(),
        Some("size 8, align 4 (2 bytes of padding)")
    );
    assert_eq!(
        layout("word", 0).as_deref(),
        Some("offset 4, size 4, align 4")
    );
    assert_eq!(
        layout("hi16", 0).as_deref(),
        Some("offset 6, size 2, align 2")
    );
    assert_eq!(
        layout("hi16", 1).as_deref(),
        Some("offset 6, size 2, align 2")
    );
    // `#as using`: a member reached through it is at its offset in the outer struct.
    assert_eq!(layout("Player ::", 0).as_deref(), Some("size 24, align 8"));
    assert_eq!(
        layout_hover(&s, "id;", 0),
        "id: u32\noffset 0, size 4, align 4"
    );
    assert_eq!(
        layout("health;", 0).as_deref(),
        Some("offset 4, size 4, align 4")
    );
    // Variables of aggregate types show their type's size; scalars do not.
    assert_eq!(
        layout_hover(&s, "p: Player", 0),
        "p: Player {\n    entity: Entity;\n    health: float32;\n    pos: [2] float64;\n}\nsize 24, align 8"
    );
    assert_eq!(layout("count", 0), None);
    assert_eq!(layout("s :=", 0), None);
    // A polymorphic struct: an instance has a layout, the definition does not.
    assert_eq!(
        layout_hover(&s, "Node(u8)", 0),
        "#scope_export Node(u8) :: struct { value: u8; next: *Node(u8); }\nsize 16, align 8 (7 bytes of padding)"
    );
    assert_eq!(layout("Node ::", 0), None);
    assert_eq!(layout("value: T", 0), None);
    // An enum with an explicit base, a fixed array alias.
    assert_eq!(layout("Small ::", 0).as_deref(), Some("size 1, align 1"));
    assert_eq!(
        layout_hover(&s, "Quad ::", 0),
        "#scope_export Quad :: [4] u16\nsize 8, align 2"
    );
    assert_eq!(layout("q: Quad", 0).as_deref(), Some("size 8, align 2"));
}

#[test]
fn layout_hovers_are_markdown_paragraphs() {
    let mut s = session();

    s.open(uri(), 1, LAYOUT.into()).unwrap();
    let hover = s
        .hover_as(
            &uri(),
            after(LAYOUT, "Pair ::", 0, 7),
            jai_language_server::MarkupKind::Markdown,
        )
        .unwrap()
        .expect("hover")
        .contents
        .value;

    assert_eq!(
        hover,
        "```jai\n#scope_export Pair :: struct { a: u8; b: s32; }\n```\n\nsize 8, align 4 (3 bytes of padding)"
    );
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

fn asm_session(statement: &str) -> (Session, String) {
    let mut s = session();
    let text = ASM.replace("ADD_HERE", statement);

    s.open(uri(), 1, text.clone()).unwrap();
    (s, text)
}

fn items(s: &Session, at: Position) -> Vec<CompletionItem> {
    s.completion(&uri(), at).unwrap().items
}

fn names(s: &Session, at: Position) -> Vec<String> {
    items(s, at).into_iter().map(|i| i.label).collect()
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
    let (s, text) = asm_session("vpad");
    let found = items(&s, after(&text, "vpad", 0, 0));

    assert_ne!(found, [] as [jai_language_server::CompletionItem; 0]);
    assert!(
        found.iter().all(|i| i.label.starts_with("vpad")),
        "{found:?}"
    );
    let vpaddd = found.iter().find(|i| i.label == "vpaddd").expect("vpaddd");

    assert_eq!(vpaddd.kind, CompletionKind::Instruction);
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

    let (s, text) = asm_session("sha");

    assert!(names(&s, after(&text, "sha", 0, 0)).contains(&"sha256rnds2".to_string()));
    let (s, text) = asm_session("kandn");

    assert_eq!(
        names(&s, after(&text, "kandn", 0, 0)),
        ["kandnb", "kandnd", "kandnq", "kandnw"]
    );
}

#[test]
fn an_arm64_asm_block_completes_arm64_instructions_only() {
    let mut s = session();
    let text = "main :: () {\n    x := 1;\n    #asm ARM64 {\n        cs\n    }\n}\n";

    s.open(uri(), 1, text.into()).unwrap();
    let found = names(&s, after(text, "        cs", 0, 0));

    assert_eq!(found, ["csel", "cset", "csetm", "csinc", "csinv", "csneg"]);
}

#[test]
fn asm_operand_completion_offers_registers_and_jai_variables() {
    let (s, text) = asm_session("add acc, ");
    let found = items(&s, after(&text, "add acc, ", 0, 0));
    let has = |name: &str| found.iter().find(|i| i.label == name);

    assert_eq!(has("acc").unwrap().detail, "gpr register (#asm)");
    assert_eq!(has("v").unwrap().detail, "vec register (#asm)");
    // `w:` was declared inline as the destination of a vector instruction.
    assert_eq!(has("w").unwrap().detail, "vec register (#asm)");
    assert_eq!(has("total").unwrap().kind, CompletionKind::Variable);
    assert!(has("p").is_some(), "{found:?}");
    assert!(has("LIMIT").is_some(), "{found:?}");
    // Procedures are not operands; neither are instructions.
    assert!(has("print").is_none() && has("add").is_none(), "{found:?}");
    let (s, text) = asm_session("add acc, to");

    assert_eq!(names(&s, after(&text, "acc, to", 0, 0)), ["total"]);
}

#[test]
fn asm_operands_complete_the_members_of_a_jai_value() {
    let mut s = session();
    let text = "Pair :: struct { first: *u8; second: *u8; }\n\nmain :: () {\n    lanes: [4] u32;\n    pair: Pair;\n    #asm {\n        movdqu [lanes.data], v:;\n        movdqu v, [pair.sec\n    }\n}\n";

    s.open(uri(), 1, text.into()).unwrap();
    assert_eq!(names(&s, after(text, "[lanes.", 0, 0)), ["count", "data"]);
    assert!(names(&s, after(text, "[pair.sec", 0, 0)).contains(&"second".to_string()));
}

#[test]
fn asm_declarations_classes_pins_and_features_complete() {
    let (s, text) = asm_session("k: o");

    assert_eq!(names(&s, after(&text, "k: o", 0, 0)), ["omr"]);
    let (s, text) = asm_session("t: gpr === r1");
    let pins = names(&s, after(&text, "=== r1", 0, 0));

    assert!(pins.contains(&"r12".to_string()) && pins.iter().all(|l| l.starts_with("r1")));
    // At the start of a statement: declaration snippets alongside the instructions.
    let (s, text) = asm_session("");
    let found = items(&s, after(&text, "[p];\n        ", 0, 0));
    let decl = found
        .iter()
        .find(|i| i.label == "name: vec")
        .expect("vec declaration");

    assert_eq!(decl.kind, CompletionKind::Snippet);
    assert_eq!(decl.insert_text.as_deref(), Some("${1:name}: vec;"));
    let mut s = session();
    let text = ASM
        .replace("#asm AVX2 {", "#asm AVX51 {")
        .replace("ADD_HERE", "");

    s.open(uri(), 1, text.clone()).unwrap();
    let features = names(&s, after(&text, "AVX51", 0, 0));

    assert!(features.contains(&"AVX512F".to_string()), "{features:?}");
    assert!(features.iter().all(|l| l.starts_with("AVX51")));
}

#[test]
fn asm_hover_shows_the_instruction_and_register_classes() {
    let (s, text) = asm_session("");
    let shown = hover(&s, after(&text, "vpaddd", 0, 2));

    assert!(
        shown.starts_with("vpaddd dst: vec, a: vec, b: vec/mem\n"),
        "{shown}"
    );
    assert!(shown.contains("Add packed dwords"), "{shown}");
    assert!(shown.contains("Requires AVX2"), "{shown}");
    let shown = hover(&s, after(&text, "mov acc", 0, 1));

    assert!(shown.starts_with("acc: gpr\n"), "{shown}");
    let shown = hover(&s, after(&text, "w:, v", 0, 1));

    assert!(shown.starts_with("v: vec\n"), "{shown}");
}

#[test]
fn asm_signature_help_lists_operand_forms() {
    let (s, text) = asm_session("vpaddd w, v, ");
    let help = s
        .signature_help(&uri(), after(&text, "vpaddd w, v, ", 0, 0))
        .unwrap()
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
    let mut s = session();
    let text = "main :: () {\n    total: s64 = 1;\n    #asm {\n        x: gpr;\n        ad\n}\n";

    s.open(uri(), 1, text.into()).unwrap();
    let found = names(&s, after(text, "        ad", 0, 0));

    assert!(found.contains(&"add".to_string()), "{found:?}");
    assert!(found.contains(&"adcx".to_string()), "{found:?}");
    // Nothing closes the block or the procedure.
    let text = "main :: () {\n    total: s64 = 1;\n    #asm {\n        x: gpr;\n        add x, ";

    replace_text(&mut s, 2, text);
    let found = names(&s, after(text, "add x, ", 0, 0));

    assert!(found.contains(&"x".to_string()), "{found:?}");
    assert!(found.contains(&"total".to_string()), "{found:?}");
}

#[test]
fn asm_completion_works_after_a_bare_unterminated_open_brace() {
    let mut s = session();
    let text = "main :: () {\n    #asm {";

    s.open(uri(), 1, text.into()).unwrap();
    let found = items(&s, after(text, "#asm {", 0, 0));

    assert!(
        found.iter().any(|i| i.label == "add"),
        "{:?}",
        found.iter().map(|i| &i.label).collect::<Vec<_>>()
    );
    assert!(found.iter().any(|i| i.kind == CompletionKind::Snippet));
    // A comment holding the directive is not a block.
    let text = "main :: () {\n    // #asm {\n    ad";

    replace_text(&mut s, 2, text);
    let found = items(&s, after(text, "    ad", 0, 0));

    assert!(found.iter().all(|i| i.kind != CompletionKind::Instruction));
}

#[test]
fn asm_items_are_not_offered_outside_asm_blocks() {
    let (mut s, _) = asm_session("");
    let text = ASM
        .replace("ADD_HERE", "")
        .replace("    print(", "    vpad\n    print(");

    replace_text(&mut s, 2, &text);
    let found = items(&s, after(&text, "    vpad\n", 0, 1));

    assert!(
        found.iter().all(|i| i.kind != CompletionKind::Instruction),
        "{found:?}"
    );
    let found = items(&s, after(&text, "    print", 0, 2));

    assert!(found.iter().any(|i| i.label == "print"));
    assert!(found.iter().all(|i| i.kind != CompletionKind::Instruction));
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
    let mut s = session();

    s.open(uri(), 1, text.into()).unwrap();
    let line = |marker: &str| -> Vec<u32> {
        s.definition(&uri(), after(text, marker, 0, marker.len() - 2))
            .unwrap()
            .iter()
            .map(|l| l.range.start.line)
            .collect()
    };

    assert_eq!(line("area(2.0"), [0]);
    assert_eq!(line("area(2, 3"), [1]);
    // No overload fits: the whole set.
    let mut both = line("area(\"x");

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
    let mut s = session();

    s.open(uri(), 1, text.into()).unwrap();
    let names = |at| -> Vec<String> { labels(&s, at).into_iter().map(|l| l.0).collect() };
    let colors = ["BLUE", "GREEN", "RED"];

    assert_eq!(names(after(text, "d: Color = .", 0, 0)), colors);
    assert_eq!(names(after(text, "paint(.", 0, 0)), colors);
    // The second parameter is a different enum.
    assert_eq!(names(after(text, ".RED, .SQ", 0, 0)), ["SQUARE"]);
    assert_eq!(names(after(text, "c == .", 0, 0)), colors);
    assert_eq!(names(after(text, "case .", 0, 0)), colors);
    assert_eq!(names(after(text, "d = .G", 0, 0)), ["GREEN"]);
    let kinds = labels(&s, after(text, "d: Color = .", 0, 0));

    assert!(kinds.iter().all(|k| k.1 == CompletionKind::EnumMember));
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
    let mut s = session();

    s.open(uri(), 1, text.into()).unwrap();
    let names = |at| -> Vec<String> { labels(&s, at).into_iter().map(|l| l.0).collect() };
    let dirs = ["EAST", "NORTH", "WEST"];

    assert_eq!(names(after(text, "cast(Dir) .;", 0, 1)), dirs);
    assert_eq!(names(after(text, "cast(Dir) .WEST", 0, 0)), ["WEST"]);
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

    let mut s = session();

    s.open(uri(), 1, SOURCE.into()).unwrap();
    assert_eq!(
        hover(&s, after(SOURCE, "\"%\\n\", wide", 0, 1)),
        "wide: float32"
    );
    assert_eq!(
        hover(&s, after(SOURCE, "takes_float32(narrow", 0, 1)),
        "narrow: float32"
    );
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

    let mut s = session();

    s.open(uri(), 1, SWITCH.into()).unwrap();
    assert_eq!(hover(&s, after(SWITCH, "first := ", 0, 7)), "first: s64");
    assert_eq!(
        hover(&s, after(SWITCH, "second := ", 0, 8)),
        "second: float32"
    );
    assert_eq!(
        hover(&s, after(SWITCH, "\"%\\n\", second", 0, 1)),
        "second: float32"
    );
}
