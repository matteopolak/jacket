//! Metaprogramming, format-string and navigation features against the repository's stdlib.
#[path = "features/expansion_edits.rs"]
mod expansion_edits;
#[path = "features/generated_lenses.rs"]
mod generated_lenses;
#[path = "features/hints.rs"]
mod hints;
#[path = "features/hover_and_completion.rs"]
mod hover_and_completion;
#[path = "features/quick_fixes.rs"]
mod quick_fixes;

use jai_language_server::{
    DiagnosticCode, DiagnosticSeverity, DocumentUri, InlayHintKind, JsonSession, Limits,
    MarkupKind, Position, Range, SemanticTokenKind, Session,
};
use test_support::lsp::{at_nth, environment, file_uri, session, uri};

fn everything(text: &str) -> Range {
    Range {
        start: Position {
            line: 0,
            character: 0,
        },
        end: Position {
            line: text.lines().count() as u32,
            character: 0,
        },
    }
}

fn hover(s: &Session, position: Position) -> String {
    s.hover(&uri(), position)
        .unwrap()
        .expect("hover")
        .contents
        .value
}

fn markdown(s: &Session, position: Position) -> String {
    let hover = s
        .hover_as(&uri(), position, MarkupKind::Markdown)
        .unwrap()
        .expect("hover");

    assert_eq!(hover.contents.kind, MarkupKind::Markdown);
    hover.contents.value
}

const PROGRAM: &str = r#"#import "Basic";
square :: (x: int) -> int #expand {
    `total += x;
    return x * x;
}
make_code :: () -> string { return "inserted := 40 + 2;"; }
SIZE :: #run compute(3);
compute :: (n: int) -> int { print("computing\n"); return n * 10; }
scale :: (value: int, factor: int) -> int { return value * factor; }
Kind :: enum { ONE; TWO; }
identity :: (v: $T) -> T { return v; }
main :: () {
    total := 1;
    s := square(total + 2);
    #insert #run make_code();
    #if SIZE > 10 { big := true; } else { big := false; }
    scaled := scale(5, factor = 2);
    kind := Kind.TWO;
    a := identity(3);
    b := identity("x");
    print("% and %2 of %1\n", total, s);
    print("% %\n", inserted, s);
}
"#;

#[test]
fn hovers_show_what_metaprograms_produced() {
    let mut s = session();

    s.open(uri(), 1, PROGRAM.into()).unwrap();
    let macro_hover = hover(&s, at_nth(PROGRAM, "square(total", 0, 2));

    assert!(
        macro_hover.starts_with("#scope_export square :: (x: int) -> int #expand"),
        "{macro_hover}"
    );
    assert!(
        macro_hover.contains(
            "\n─── expands to ───\ntotal += (total + 2);\nreturn (total + 2) * (total + 2);"
        ),
        "{macro_hover}"
    );
    let insert = hover(&s, at_nth(PROGRAM, "#insert", 0, 2));

    assert_eq!(insert, "#insert\n─── expands to ───\ninserted := 40 + 2;");
    let run = hover(&s, at_nth(PROGRAM, "#run compute", 0, 2));

    assert_eq!(run, "#run = 30: s64\n─── prints ───\ncomputing");
    let condition = hover(&s, at_nth(PROGRAM, "#if SIZE", 0, 1));

    assert_eq!(
        condition,
        "#if: the condition is true, the first branch is compiled"
    );
}

#[test]
fn format_string_hover_lists_each_directive() {
    let mut s = session();

    s.open(uri(), 1, PROGRAM.into()).unwrap();
    let summary = hover(&s, at_nth(PROGRAM, "\"% and", 0, 4));

    assert_eq!(
        summary,
        "\"% and %2 of %1\\n\"\n  %  → total: s64\n  %2 → s: s64\n  %1 → total: s64"
    );
    let marked = hover(&s, at_nth(PROGRAM, "%2 of", 0, 0));

    assert!(marked.contains("▸ %2 → s: s64"), "{marked}");
}

#[test]
fn markdown_hovers_fence_code_and_break_sections() {
    let mut s = session();

    s.open(uri(), 1, PROGRAM.into()).unwrap();
    let macro_hover = markdown(&s, at_nth(PROGRAM, "square(total", 0, 2));

    assert!(
        macro_hover.starts_with("```jai\n#scope_export square :: (x: int) -> int #expand"),
        "{macro_hover}"
    );
    assert!(
        macro_hover.ends_with(
            "\n```\n\n---\n\n*expands to*\n\n```jai\n\
             total += (total + 2);\nreturn (total + 2) * (total + 2);\n```"
        ),
        "{macro_hover}"
    );
    assert_eq!(
        markdown(&s, at_nth(PROGRAM, "#insert", 0, 2)),
        "```jai\n#insert\n```\n\n---\n\n*expands to*\n\n```jai\ninserted := 40 + 2;\n```"
    );
    assert_eq!(
        markdown(&s, at_nth(PROGRAM, "#run compute", 0, 2)),
        "```jai\n#run = 30: s64\n```\n\n---\n\n*prints*\n\n```text\ncomputing\n```"
    );
    assert_eq!(
        markdown(&s, at_nth(PROGRAM, "#if SIZE", 0, 1)),
        "`#if`: the condition is true, the first branch is compiled"
    );
    assert_eq!(
        markdown(&s, at_nth(PROGRAM, "return x * x", 0, 1)),
        "keyword `return`"
    );
    assert_eq!(
        markdown(&s, at_nth(PROGRAM, "scale(5", 0, 1)),
        "```jai\n#scope_export scale :: (value: int, factor: int) -> int\n```"
    );
    // An overload set: one declaration per overload, the documented ones followed by
    // their docs.
    let overloads = markdown(&s, at_nth(PROGRAM, "print(\"% and", 0, 1));

    assert!(
        overloads.starts_with("```jai\n#scope_export print :: ("),
        "{overloads}"
    );
    assert!(
        overloads.contains("Writes the formatted text to standard output"),
        "{overloads}"
    );
    assert_eq!(
        overloads.matches("\n#scope_export print :: (").count(),
        3,
        "{overloads}"
    );
}

#[test]
fn markdown_format_hover_is_a_list_with_the_hovered_row_bold() {
    let mut s = session();

    s.open(uri(), 1, PROGRAM.into()).unwrap();
    assert_eq!(
        markdown(&s, at_nth(PROGRAM, "%2 of", 0, 0)),
        "```jai\n\"% and %2 of %1\\n\"\n```\n\n\
         - `%` → `total: s64`\n\
         - **`%2`** → `s: s64`\n\
         - `%1` → `total: s64`"
    );
    assert_eq!(
        markdown(&s, at_nth(PROGRAM, "% %\\n", 0, 0)),
        "```jai\n\"% %\\n\"\n```\n\n\
         - **`%`** → `inserted: s64`\n\
         - `%` → `s: s64`"
    );
}

#[test]
fn inlay_hints_show_types_parameters_and_run_values() {
    let mut s = session();

    s.open(uri(), 1, PROGRAM.into()).unwrap();
    let hints = s.inlay_hints(&uri(), everything(PROGRAM)).unwrap();
    let find = |label: &str| {
        hints
            .iter()
            .find(|h| h.label == label)
            .unwrap_or_else(|| panic!("no hint {label}: {hints:?}"))
    };
    let total = find(": s64");

    assert_eq!(total.position, at_nth(PROGRAM, "total := 1", 0, 5));
    assert_eq!(total.kind, Some(InlayHintKind::Type));
    assert_eq!(
        find(": string").position,
        at_nth(PROGRAM, "b := identity", 0, 1)
    );
    let value = find("value:");

    assert_eq!(value.position, at_nth(PROGRAM, "5, factor", 0, 0));
    assert_eq!(value.kind, Some(InlayHintKind::Parameter));
    // A named argument needs no hint, and `kind := Kind.TWO` says its type.
    assert!(!hints.iter().any(|h| h.label == "factor:"), "{hints:?}");
    assert!(!hints.iter().any(|h| h.label == ": Kind"), "{hints:?}");
    // Only parameters sharing a type get names: `scale` has two ints, but `print`'s
    // format string and `identity`'s single parameter are unambiguous.
    assert!(
        !hints
            .iter()
            .any(|h| h.kind == Some(InlayHintKind::Parameter) && h.label != "value:"),
        "{hints:?}"
    );
    assert_eq!(
        find("= 30").position,
        at_nth(PROGRAM, "SIZE :: #run compute(3)", 0, 23)
    );
}

#[test]
fn inlay_hints_read_loops_as_fully_written() {
    const LOOPS: &str = "xs: [3] string;\n\
        main :: () {\n\
        \x20   for xs { print(\"%\", it); }\n\
        \x20   for 1..4 { print(\"%\", it_index); }\n\
        \x20   for value: xs { print(\"%\", it_index); }\n\
        \x20   for v, n: xs { }\n\
        \x20   for *p: xs { }\n\
        \x20   for r, k: 1..4 { }\n\
        }\n";

    let mut s = session();

    s.open(uri(), 1, LOOPS.into()).unwrap();
    let hints = s.inlay_hints(&uri(), everything(LOOPS)).unwrap();
    let loops: Vec<_> = hints
        .iter()
        .filter(|h| h.kind == Some(InlayHintKind::Type))
        .map(|h| (h.position, h.label.as_str(), h.padding_right))
        .collect();
    let want = [
        // Neither name: both, ahead of the iterated expression.
        (
            at_nth(LOOPS, "xs {", 0, 0),
            "it: string, it_index: s64:",
            true,
        ),
        (
            at_nth(LOOPS, "1..4 {", 0, 0),
            "it: s64, it_index: s64:",
            true,
        ),
        // A named value leaves only the index implicit, after the name.
        (
            at_nth(LOOPS, "value", 0, 5),
            ": string, it_index: s64",
            false,
        ),
        // Both named: a type after each.
        (at_nth(LOOPS, "v,", 0, 1), ": string", false),
        (at_nth(LOOPS, "n:", 0, 1), ": s64", false),
        // By pointer: the type the loop declares.
        (at_nth(LOOPS, "p:", 0, 1), ": *string, it_index: s64", false),
        (at_nth(LOOPS, "r,", 0, 1), ": s64", false),
        (at_nth(LOOPS, "k:", 0, 1), ": s64", false),
    ];

    for w in want {
        assert!(loops.contains(&w), "missing {w:?} in {loops:?}");
    }

    assert_eq!(loops.len(), want.len(), "{loops:?}");
}

fn type_labels(text: &str) -> Vec<(Position, String)> {
    let mut s = session();

    s.open(uri(), 1, text.into()).unwrap();
    s.inlay_hints(&uri(), everything(text))
        .unwrap()
        .iter()
        .filter(|h| h.kind == Some(InlayHintKind::Type))
        .map(|h| (h.position, h.label.clone()))
        .collect()
}

const POLY_BODY: &str = "names :: () -> [] string { return .[]; }\n\
    pair :: ($T: Type, x: T) -> T {\n\
    \x20   words := names();\n\
    \x20   copy := x;\n\
    \x20   return copy;\n\
    }\n\
    main :: () {\n\
    \x20   a := pair(int, 1);\n\
    \x20   POLY_SECOND\n\
    }\n";

#[test]
fn inlay_hints_inside_a_polymorphic_body_come_from_its_instances() {
    // One instance: both names get their type.
    let text = POLY_BODY.replace("POLY_SECOND", "");
    let hints = type_labels(&text);

    assert!(
        hints.contains(&(at_nth(&text, "copy :=", 0, 4), ": s64".into())),
        "{hints:?}"
    );
    assert!(
        hints.contains(&(at_nth(&text, "words :=", 0, 5), ": [] string".into())),
        "{hints:?}"
    );

    // Two instances: a type that does not depend on T stays, one that does is written as T.
    let text = POLY_BODY.replace("POLY_SECOND", "b := pair(string, \"s\");");
    let hints = type_labels(&text);

    assert!(
        hints.contains(&(at_nth(&text, "words :=", 0, 5), ": [] string".into())),
        "{hints:?}"
    );
    assert!(
        hints.contains(&(at_nth(&text, "copy :=", 0, 4), ": T".into())),
        "{hints:?}"
    );

    // A parameter built from the type variable does not hide what is independent of it.
    let text = "Box :: struct ($T: Type) { v: T; }\n\
        B :: Box(int).{v = 1};\n\
        names :: () -> [] string { return .[]; }\n\
        parse :: ($T: Type, $box: Box(T)) -> T {\n\
        \x20   words := names();\n\
        \x20   return box.v;\n\
        }\n\
        main :: () {\n\
        \x20   n := parse(int, B);\n\
        }\n";
    let hints = type_labels(text);

    assert!(
        hints.contains(&(at_nth(text, "words :=", 0, 5), ": [] string".into())),
        "{hints:?}"
    );

    // Never called: the body is read with its type variables as written.
    let text = POLY_BODY
        .replace("POLY_SECOND", "")
        .replace("a := pair(int, 1);", "");
    let hints = type_labels(&text);

    assert!(
        hints.contains(&(at_nth(&text, "copy :=", 0, 4), ": T".into())),
        "{hints:?}"
    );
}

fn loop_type_hints(text: &str) -> Vec<(Position, String, bool)> {
    let mut s = session();

    s.open(uri(), 1, text.into()).unwrap();
    let hints = s.inlay_hints(&uri(), everything(text)).unwrap();

    hints
        .iter()
        .filter(|h| h.kind == Some(InlayHintKind::Type))
        .map(|h| (h.position, h.label.clone(), h.padding_right))
        .collect()
}

fn assert_loop_hints(text: &str, want: &[(Position, &str, bool)]) {
    let hints = loop_type_hints(text);

    for (position, label, padded) in want {
        assert!(
            hints.contains(&(*position, label.to_string(), *padded)),
            "missing {label} in {hints:?}"
        );
    }

    assert_eq!(hints.len(), want.len(), "{hints:?}");
}

#[test]
fn inlay_hints_read_named_iterator_loops_as_fully_written() {
    const LOOPS: &str = "utf8 :: (text: string, body: Code, flags: For_Flags) #expand {\n\
        \x20   `it_index : s64 = 0;\n\
        \x20   while `it_index < text.count {\n\
        \x20       `it : u32 = text[`it_index];\n\
        \x20       #insert body;\n\
        \x20       `it_index += 1;\n\
        \x20   }\n\
        }\n\
        main :: () {\n\
        \x20   for :utf8 \"hello\" { }\n\
        \x20   for :utf8 c, i: \"hello\" { }\n\
        }\n";

    assert_loop_hints(
        LOOPS,
        &[
            (
                at_nth(LOOPS, "\"hello\" { }", 0, 0),
                "it: u32, it_index: s64:",
                true,
            ),
            (at_nth(LOOPS, "c,", 0, 1), ": u32", false),
            (at_nth(LOOPS, "i:", 0, 1), ": s64", false),
        ],
    );
}

#[test]
fn inlay_hints_read_a_structs_own_for_expansion_as_fully_written() {
    const LOOPS: &str = "Bag :: struct { items: [2] string; }\n\
        for_expansion :: (bag: *Bag, body: Code, flags: For_Flags) #expand {\n\
        \x20   i : s64 = 0;\n\
        \x20   while i < 2 {\n\
        \x20       `it : string = bag.items[i];\n\
        \x20       `it_index : s64 = i;\n\
        \x20       #insert body;\n\
        \x20       i += 1;\n\
        \x20   }\n\
        }\n\
        main :: () {\n\
        \x20   bag: Bag;\n\
        \x20   for value, key: bag { }\n\
        \x20   for bag { }\n\
        }\n";

    assert_loop_hints(
        LOOPS,
        &[
            (at_nth(LOOPS, "value", 0, 5), ": string", false),
            (at_nth(LOOPS, "key", 0, 3), ": s64", false),
            (
                at_nth(LOOPS, "bag { }\n}", 0, 0),
                "it: string, it_index: s64:",
                true,
            ),
        ],
    );
}

#[test]
fn inlay_hints_name_only_what_an_iterator_macro_declares() {
    const LOOPS: &str = "only_it :: (n: s64, body: Code, flags: For_Flags) #expand {\n\
        \x20   i : s64 = 0;\n\
        \x20   while i < n {\n\
        \x20       `it : u8 = 1;\n\
        \x20       #insert body;\n\
        \x20       i += 1;\n\
        \x20   }\n\
        }\n\
        main :: () {\n\
        \x20   for :only_it 3 { }\n\
        \x20   for :only_it v: 3 { }\n\
        }\n";

    assert_loop_hints(
        LOOPS,
        &[
            (at_nth(LOOPS, "3 { }\n    for", 0, 0), "it: u8:", true),
            (at_nth(LOOPS, "v:", 0, 1), ": u8", false),
        ],
    );
}

#[test]
fn inlay_hints_skip_iterator_loops_whose_macro_declares_no_it() {
    const LOOPS: &str = "pairs :: (n: s64, body: Code, flags: For_Flags) #expand {\n\
        \x20   i : s64 = 0;\n\
        \x20   while i < n {\n\
        \x20       `hello : s64 = i * 10;\n\
        \x20       #insert body;\n\
        \x20       i += 1;\n\
        \x20   }\n\
        }\n\
        main :: () {\n\
        \x20   for :pairs 3 { print(\"%\", hello); }\n\
        }\n";

    assert_loop_hints(LOOPS, &[]);
}

#[test]
fn inlay_hints_skip_loop_types_that_instances_disagree_on() {
    const LOOPS: &str = "each :: (xs: [] $T) {\n\
        \x20   for v: xs { }\n\
        }\n\
        main :: () {\n\
        \x20   a: [2] s64;\n\
        \x20   b: [2] string;\n\
        \x20   each(a);\n\
        \x20   each(b);\n\
        }\n";

    let mut s = session();

    s.open(uri(), 1, LOOPS.into()).unwrap();
    let hints = s.inlay_hints(&uri(), everything(LOOPS)).unwrap();

    assert!(
        !hints.iter().any(|h| h.label.starts_with(": ")),
        "{hints:?}"
    );
}

#[test]
fn code_actions_show_and_inline_expansions() {
    let mut s = session();

    s.open(uri(), 1, PROGRAM.into()).unwrap();
    let cursor = at_nth(PROGRAM, "#insert", 0, 1);
    let actions = s
        .code_actions(
            &uri(),
            Range {
                start: cursor,
                end: cursor,
            },
        )
        .unwrap();
    let titles: Vec<&str> = actions.iter().map(|a| a.title.as_str()).collect();

    assert_eq!(titles, ["Show #insert expansion", "Inline #insert"]);
    let (_, edits) = actions[1].edit.as_ref().unwrap();

    // The `;` after the call stays.
    assert_eq!(edits[0].new_text, "inserted := 40 + 2");
    assert_eq!(edits[0].range.start, at_nth(PROGRAM, "#insert", 0, 0));
    assert_eq!(edits[0].range.end, at_nth(PROGRAM, "();\n    #if", 0, 2));
    let command = actions[0].command.as_ref().unwrap();

    assert_eq!(command.command, "jai.showExpansion");
    let target = command.arguments[0]["uri"].as_str().unwrap().to_owned();
    let position: Position =
        serde_json::from_value(command.arguments[0]["position"].clone()).unwrap();
    let expansion = s
        .expansion(&DocumentUri::parse(&target).unwrap(), position)
        .unwrap()
        .unwrap();

    assert_eq!(expansion.kind, "insert");
    assert!(
        expansion
            .uri
            .starts_with("jai-expansion:///lsp-test/main.jai?")
    );
    // The document is the generated text itself, so its lines are the ones a debugger stops at,
    // and its address is the one the debugger names the text by.
    assert_eq!(expansion.text, "inserted := 40 + 2;");
    assert_eq!(
        expansion.uri,
        jaic::generated::uri("/lsp-test/main.jai", 14, 4, "inserted := 40 + 2;")
    );
    assert_eq!(s.expansion_source(&expansion.uri), Some(expansion.text));
    // An address for other text names nothing this compile made.
    assert_eq!(
        s.expansion_source(&jaic::generated::uri("/lsp-test/main.jai", 14, 4, "other;")),
        None
    );
    let cursor = at_nth(PROGRAM, "#run compute", 0, 1);
    let actions = s
        .code_actions(
            &uri(),
            Range {
                start: cursor,
                end: cursor,
            },
        )
        .unwrap();

    // It printed something: replacing it would drop the output.
    assert_eq!(actions.len(), 1, "{actions:?}");
}

#[test]
fn semantic_tokens_distinguish_jai_constructs() {
    let mut s = session();

    s.open(uri(), 1, PROGRAM.into()).unwrap();
    let tokens = s.semantic_tokens(&uri()).unwrap();
    let kind_at = |position: Position| {
        tokens
            .iter()
            .find(|t| t.position == position)
            .unwrap_or_else(|| panic!("no token at {position:?}"))
    };
    let square = kind_at(at_nth(PROGRAM, "square(total", 0, 0));

    assert_eq!(square.kind, SemanticTokenKind::Function);
    assert!(square.expand);
    assert_eq!(
        kind_at(at_nth(PROGRAM, "$T", 0, 1)).kind,
        SemanticTokenKind::TypeParameter
    );
    assert_eq!(
        kind_at(at_nth(PROGRAM, "-> T", 0, 3)).kind,
        SemanticTokenKind::TypeParameter
    );
    assert_eq!(
        kind_at(at_nth(PROGRAM, "Kind.TWO", 0, 0)).kind,
        SemanticTokenKind::Type
    );
    assert_eq!(
        kind_at(at_nth(PROGRAM, "Kind.TWO", 0, 5)).kind,
        SemanticTokenKind::EnumMember
    );
    // Where the enum declares it, too.
    assert_eq!(
        kind_at(at_nth(PROGRAM, "TWO; }", 0, 0)).kind,
        SemanticTokenKind::EnumMember
    );
    let size = kind_at(at_nth(PROGRAM, "SIZE > 10", 0, 0));

    assert_eq!(size.kind, SemanticTokenKind::Variable);
    assert!(size.readonly);
    assert_eq!(
        kind_at(at_nth(PROGRAM, "%2 of", 0, 0)).kind,
        SemanticTokenKind::FormatSpecifier
    );
    assert_eq!(kind_at(at_nth(PROGRAM, "%2 of", 0, 0)).length, 2);
    assert_eq!(
        kind_at(at_nth(PROGRAM, "#insert", 0, 0)).kind,
        SemanticTokenKind::Macro
    );
}

#[test]
fn semantic_tokens_tell_local_variables_from_parameters() {
    let text = "pair :: (n: int) -> int, int { return n, n + 1; }\n\nmain :: () {\n    x := 1;\n    a, _, b := pair(x);\n    c, d := pair(a);\n    e: int;\n    a, e = pair(b);\n    for item: int.[c, d, e] x += item;\n}\n";
    let mut s = session();

    s.open(uri(), 1, text.into()).unwrap();
    let tokens = s.semantic_tokens(&uri()).unwrap();
    let kind_at = |needle: &str, nth: usize| {
        let position = at_nth(text, needle, nth, 0);

        tokens
            .iter()
            .find(|t| t.position == position)
            .unwrap_or_else(|| panic!("no token at {needle}"))
            .kind
    };

    assert_eq!(kind_at("n: int", 0), SemanticTokenKind::Parameter);

    for (needle, nth) in [
        ("x := 1", 0),
        ("a, _", 0),
        ("b := pair", 0),
        ("c, d", 0),
        ("d := pair", 0),
        ("e: int", 0),
        ("a, e =", 0),
        ("e = pair", 0),
        ("item:", 0),
        ("x += item", 0),
    ] {
        assert_eq!(
            kind_at(needle, nth),
            SemanticTokenKind::Variable,
            "{needle}"
        );
    }
}

#[test]
fn semantic_tokens_leave_language_tagged_here_strings_to_the_editor() {
    const TEXT: &str =
        "SHADER :: #string,cr wgsl\n@vertex fn vs() {}\nwgsl;\nTEXT :: #string END\nplain\nEND;\n";

    let mut s = Session::new(Limits::default(), test_support::lsp::lean_environment());

    s.open(uri(), 1, TEXT.into()).unwrap();
    let tokens = s.semantic_tokens(&uri()).unwrap();
    let strings: Vec<u32> = tokens
        .iter()
        .filter(|t| t.kind == SemanticTokenKind::String)
        .map(|t| t.position.line)
        .collect();

    // Only the untagged here-string, one token per line.
    assert_eq!(strings, [3, 4, 5], "{tokens:?}");
    assert!(
        tokens
            .iter()
            .any(|t| t.position == at_nth(TEXT, "SHADER", 0, 0))
    );
}

#[test]
fn references_type_definitions_and_signature_help() {
    let mut s = session();

    s.open(uri(), 1, PROGRAM.into()).unwrap();
    let refs = s
        .references(&uri(), at_nth(PROGRAM, "total := 1", 0, 1), true)
        .unwrap();
    let starts: Vec<Position> = refs.iter().map(|r| r.range.start).collect();

    assert!(
        starts.contains(&at_nth(PROGRAM, "total := 1", 0, 0)),
        "{starts:?}"
    );
    assert!(
        starts.contains(&at_nth(PROGRAM, "total + 2", 0, 0)),
        "{starts:?}"
    );
    assert!(
        starts.contains(&at_nth(PROGRAM, "total, s)", 0, 0)),
        "{starts:?}"
    );
    let calls = s
        .references(&uri(), at_nth(PROGRAM, "scale ::", 0, 1), false)
        .unwrap();

    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0].range.start, at_nth(PROGRAM, "scale(5", 0, 0));
    let types = s
        .type_definition(&uri(), at_nth(PROGRAM, "kind :=", 0, 1))
        .unwrap();

    assert_eq!(types.len(), 1, "{types:?}");
    assert_eq!(types[0].range.start, at_nth(PROGRAM, "Kind :: enum", 0, 0));
    let help = s
        .signature_help(&uri(), at_nth(PROGRAM, "factor = 2", 0, 0))
        .unwrap()
        .unwrap();

    assert_eq!(
        help.signatures[help.active_signature].label,
        "#scope_export scale :: (value: int, factor: int) -> int"
    );
    assert_eq!(help.active_parameter, 1);
    // While typing: the call does not parse yet.
    let typing = PROGRAM.replace("    kind := Kind.TWO;\n", "    x := scale(1, \n");
    let mut s = session();

    s.open(uri(), 1, typing.clone()).unwrap();
    let help = s
        .signature_help(&uri(), at_nth(&typing, "scale(1, ", 0, 9))
        .unwrap()
        .unwrap();

    assert_eq!(help.signatures[0].parameters, ["value: int", "factor: int"]);
    assert_eq!(help.active_parameter, 1);
}

#[test]
fn outline_folding_lenses_and_workspace_symbols() {
    let mut s = session();

    s.open(uri(), 1, PROGRAM.into()).unwrap();
    let symbols = s.workspace_symbols("SCA");

    assert_eq!(symbols.len(), 1);
    assert_eq!(symbols[0].name, "scale");
    let folds = s.folding_ranges(&uri()).unwrap();
    let main = at_nth(PROGRAM, "main ::", 0, 0).line;

    assert!(folds.iter().any(|f| f.start_line == main), "{folds:?}");
    let lenses: Vec<_> = s
        .code_lenses(&uri())
        .unwrap()
        .into_iter()
        .filter(|lens| lens.command.command == "jai.showPolymorphs")
        .collect();

    assert_eq!(lenses.len(), 1, "{lenses:?}");
    assert_eq!(lenses[0].range.start, at_nth(PROGRAM, "identity ::", 0, 0));
    assert_eq!(lenses[0].command.title, "2 polymorphs: T = s64; T = string");
    assert_eq!(
        s.polymorphs(&uri(), lenses[0].range.start),
        ["T = s64", "T = string"]
    );
}

#[test]
fn protocol_exposes_the_new_requests() {
    let mut json = JsonSession::new(Limits::default(), environment());
    let send = |json: &mut JsonSession, message: serde_json::Value| -> serde_json::Value {
        let out = json.handle_json(&message.to_string()).unwrap();

        // The answer, not a notification that came with it: the unit cache's log lines are
        // process-wide, so any session may carry another test's.
        out.iter()
            .map(|m| serde_json::from_str::<serde_json::Value>(m).unwrap())
            .rfind(|m| m["id"] == message["id"])
            .unwrap_or(serde_json::Value::Null)
    };
    let init = send(
        &mut json,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
    );
    let caps = &init["result"]["capabilities"];

    for key in [
        "inlayHintProvider",
        "codeActionProvider",
        "executeCommandProvider",
        "referencesProvider",
        "signatureHelpProvider",
        "foldingRangeProvider",
        "codeLensProvider",
        "workspaceSymbolProvider",
        "typeDefinitionProvider",
        "documentHighlightProvider",
        "renameProvider",
    ] {
        assert!(!caps[key].is_null(), "{key}");
    }

    assert!(
        caps["semanticTokensProvider"]["legend"]["tokenTypes"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("formatSpecifier"))
    );
    send(
        &mut json,
        serde_json::json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri().as_str(), "languageId": "jai", "version": 1, "text": PROGRAM}}}),
    );
    let document = serde_json::json!({"uri": uri().as_str()});
    let hints = send(
        &mut json,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "textDocument/inlayHint", "params": {
            "textDocument": document, "range": everything(PROGRAM)}}),
    );

    assert!(
        hints["result"]
            .as_array()
            .unwrap()
            .iter()
            .any(|h| h["label"] == ": s64" && h["kind"] == 1),
        "{hints}"
    );
    let position = at_nth(PROGRAM, "#insert", 0, 1);
    let actions = send(
        &mut json,
        serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "textDocument/codeAction", "params": {
            "textDocument": document, "range": {"start": position, "end": position}, "context": {"diagnostics": []}}}),
    );
    let show = &actions["result"][0]["command"];

    assert_eq!(show["command"], "jai.showExpansion");
    let inline = &actions["result"][1]["edit"]["changes"][uri().as_str()][0];

    assert_eq!(inline["newText"], "inserted := 40 + 2");
    let executed = send(
        &mut json,
        serde_json::json!({"jsonrpc": "2.0", "id": 4, "method": "workspace/executeCommand", "params": {
            "command": "jai.showExpansion", "arguments": show["arguments"]}}),
    );
    let expansion_uri = executed["result"]["uri"].as_str().unwrap().to_string();

    assert!(expansion_uri.starts_with("jai-expansion:"));
    let direct = send(
        &mut json,
        serde_json::json!({"jsonrpc": "2.0", "id": 5, "method": "jai/expansion", "params": {
            "textDocument": document, "position": position}}),
    );

    assert_eq!(direct["result"], executed["result"]);
    let source = send(
        &mut json,
        serde_json::json!({"jsonrpc": "2.0", "id": 6, "method": "jai/source", "params": {"uri": expansion_uri}}),
    );

    assert_eq!(source["result"], executed["result"]["text"]);

    for (id, method) in [
        (7, "textDocument/references"),
        (8, "textDocument/signatureHelp"),
        (9, "textDocument/typeDefinition"),
        (10, "textDocument/documentHighlight"),
    ] {
        let reply = send(
            &mut json,
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": method, "params": {
                "textDocument": document, "position": at_nth(PROGRAM, "total := 1", 0, 1),
                "context": {"includeDeclaration": true}}}),
        );

        assert!(reply.get("error").is_none(), "{method}: {reply}");
    }

    for (id, method) in [
        (11, "textDocument/foldingRange"),
        (12, "textDocument/codeLens"),
    ] {
        let reply = send(
            &mut json,
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": method, "params": {"textDocument": document}}),
        );

        assert!(
            reply["result"].as_array().is_some_and(|a| !a.is_empty()),
            "{method}: {reply}"
        );
    }

    let symbols = send(
        &mut json,
        serde_json::json!({"jsonrpc": "2.0", "id": 13, "method": "workspace/symbol", "params": {"query": "identity"}}),
    );

    assert_eq!(symbols["result"][0]["name"], "identity");
}

#[test]
fn rename_edits_every_reference() {
    let mut s = session();

    s.open(uri(), 1, PROGRAM.into()).unwrap();
    let position = at_nth(PROGRAM, "scale(5", 0, 2);
    let range = s.prepare_rename(&uri(), position).unwrap().unwrap();

    assert_eq!(range.start, at_nth(PROGRAM, "scale(5", 0, 0));
    let edits = s.rename(&uri(), position, "resize").unwrap().unwrap();

    assert_eq!(edits.len(), 1);
    let starts: Vec<Position> = edits[0].1.iter().map(|e| e.range.start).collect();

    assert_eq!(
        starts,
        [
            at_nth(PROGRAM, "scale ::", 0, 0),
            at_nth(PROGRAM, "scale(5", 0, 0)
        ]
    );
    assert!(edits[0].1.iter().all(|e| e.new_text == "resize"));
    // Locals and enum members rename too.
    let local = s
        .rename(&uri(), at_nth(PROGRAM, "total := 1", 0, 1), "sum")
        .unwrap()
        .unwrap();

    // The declaration, two uses, and `` `total `` in the macro body (the caller's local).
    assert_eq!(local[0].1.len(), 4, "{local:?}");
    assert_eq!(
        local[0].1[0].range.start,
        at_nth(PROGRAM, "total += x", 0, 0)
    );
    assert!(s.rename(&uri(), position, "two words").is_err());
    assert!(
        s.prepare_rename(&uri(), at_nth(PROGRAM, "Kind.TWO", 0, 6))
            .unwrap()
            .is_some()
    );
}

#[test]
fn keywords_are_described_without_the_language_name() {
    let mut s = session();

    s.open(uri(), 1, PROGRAM.into()).unwrap();
    assert_eq!(
        hover(&s, at_nth(PROGRAM, "return x * x", 0, 1)),
        "keyword return"
    );
    let items = s
        .completion(&uri(), at_nth(PROGRAM, "total := 1", 0, 0))
        .unwrap()
        .items;
    let keyword = items.iter().find(|i| i.label == "return").unwrap();

    assert_eq!(keyword.detail, "keyword");
}

const CODE_MACRO: &str = r#"#import "Basic";
twice :: (body: Code) #expand {
    #insert body;
    #insert body;
}
describe :: (v: $T) {
    #if T == string { print("text\n"); } else { print("other\n"); }
}
main :: () {
    twice(#code print("hi\n"));
    describe(1);
    describe("x");
    #if OS == .NONE { never := 1; }
}
"#;

const TYPED_CODE: &str = r#"#import "Basic";
take :: (body: Code) #expand {
    value := #insert body;
    print("%\n", value);
}
main :: () {
    total := 3;
    take(#code,typed total + 1);
}
"#;

#[test]
fn a_typed_code_argument_is_read_like_any_expression() {
    let mut s = session();

    s.open(uri(), 1, TYPED_CODE.into()).unwrap();
    let hovered = hover(&s, at_nth(TYPED_CODE, "total + 1", 0, 1));

    assert!(hovered.contains("total: s64"), "{hovered}");
}

#[test]
fn code_arguments_instances_and_untaken_branches() {
    let mut s = session();

    s.open(uri(), 1, CODE_MACRO.into()).unwrap();
    let twice = hover(&s, at_nth(CODE_MACRO, "twice(#code", 0, 1));

    assert!(
        twice.ends_with("\n─── expands to ───\nprint(\"hi\\n\");\nprint(\"hi\\n\");"),
        "{twice}"
    );
    assert_eq!(
        hover(&s, at_nth(CODE_MACRO, "#if T", 0, 1)),
        "#if: the condition is true for some instances and false for others"
    );
    assert_eq!(
        hover(&s, at_nth(CODE_MACRO, "#if OS", 0, 1)),
        "#if: the condition is false, the else branch is compiled"
    );
}

const LINTED: &str = r#"#import "Basic";
main :: () {
    leftover := 5;
    ready := leftover > 0;
    if ready == true print("ready\n");
}
"#;

#[test]
fn lints_are_diagnostics_with_quick_fixes() {
    let mut s = session();

    s.open(uri(), 1, LINTED.into()).unwrap();
    let lints: Vec<_> = s
        .diagnostics(&uri())
        .unwrap()
        .into_iter()
        .filter(|d| matches!(d.code, DiagnosticCode::Rule(_)))
        .collect();

    assert_eq!(lints.len(), 1, "{lints:?}");
    assert_eq!(lints[0].code, DiagnosticCode::rule("bool_comparison"));
    assert_eq!(lints[0].severity, DiagnosticSeverity::Warning);
    assert_eq!(lints[0].range.start, at_nth(LINTED, "ready == true", 0, 0));
    let cursor = at_nth(LINTED, "== true", 0, 0);
    let actions = s
        .code_actions(
            &uri(),
            Range {
                start: cursor,
                end: cursor,
            },
        )
        .unwrap();

    // The quick fix, then the action that applies every safe fix.
    assert_eq!(actions.len(), 2, "{actions:?}");
    assert_eq!(actions[0].kind, Some("quickfix"));
    assert_eq!(actions[0].title, "Write `ready`");
    assert_eq!(actions[0].rule, Some("bool_comparison"));
    assert!(actions[0].is_preferred);
    assert_eq!(actions[0].diagnostics, lints);
    let (_, edits) = actions[0].edit.as_ref().unwrap();

    // Only ` == true` is removed.
    assert_eq!(edits[0].new_text, "");
    assert_eq!(actions[1].kind, Some("source.fixAll.jailint"));
    // Over the wire: the rule is the code and jailint the source.
    let mut json = JsonSession::new(Limits::default(), environment());
    let init = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}});

    json.handle_json(&init.to_string()).unwrap();
    let open = serde_json::json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
        "textDocument": {"uri": uri().as_str(), "languageId": "jai", "version": 1, "text": LINTED}}});
    let published: serde_json::Value = json
        .handle_json(&open.to_string())
        .unwrap()
        .iter()
        .map(|m| serde_json::from_str::<serde_json::Value>(m).unwrap())
        .find(|m| m["method"] == "textDocument/publishDiagnostics")
        .unwrap();
    let diagnostic = &published["params"]["diagnostics"][0];

    assert_eq!(diagnostic["code"], "bool_comparison");
    assert_eq!(diagnostic["source"], "jailint");
    assert_eq!(
        diagnostic["codeDescription"]["href"],
        "https://jacket.matteopolak.com/lint-rules/bool_comparison"
    );
}

/// Send one request over the JSON protocol and return its result.
fn request(json: &mut JsonSession, method: &str, params: serde_json::Value) -> serde_json::Value {
    let message =
        serde_json::json!({"jsonrpc": "2.0", "id": 7, "method": method, "params": params});
    let replies = json.handle_json(&message.to_string()).unwrap();

    replies
        .iter()
        .map(|m| serde_json::from_str::<serde_json::Value>(m).unwrap())
        .find(|m| m["id"] == 7)
        .expect("a reply")["result"]
        .clone()
}

/// Send a notification; the messages the server sends back.
fn notify(
    json: &mut JsonSession,
    method: &str,
    params: serde_json::Value,
) -> Vec<serde_json::Value> {
    let message = serde_json::json!({"jsonrpc": "2.0", "method": method, "params": params});

    json.handle_json(&message.to_string())
        .unwrap()
        .iter()
        .map(|m| serde_json::from_str::<serde_json::Value>(m).unwrap())
        .collect()
}

const TWO_LINTS: &str = r#"#import "Basic";
flag :: () -> bool { return true; }
main :: () {
    a := flag();
    b := flag();
    if a == true print("a\n");
    if b == false print("b\n");
}
"#;

/// A JSON session with `text` open as `uri()`.
fn opened(text: &str) -> JsonSession {
    let mut json = JsonSession::new(Limits::default(), environment());
    let init = request(&mut json, "initialize", serde_json::json!({}));
    let kinds = &init["capabilities"]["codeActionProvider"]["codeActionKinds"];

    assert!(
        kinds
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("source.fixAll.jailint")),
        "{kinds}"
    );
    notify(
        &mut json,
        "textDocument/didOpen",
        serde_json::json!({"textDocument": {
            "uri": uri().as_str(), "languageId": "jai", "version": 1, "text": text}}),
    );
    json
}

#[test]
fn basic_temp_and_exit_resolve_after_incremental_member_edits() {
    // Semantic requests only: this document has no #run and is never executed.
    let text = "#import \"Basic\";\nBasic :: #import \"Basic\";\nmain :: () {\n    allocator := Basic.temp;\n    assert(allocator.proc != null);\n    exit(1);\n    Basic.exit(1);\n}\n";
    let mut json = opened(text);
    let params = |position| serde_json::json!({"textDocument": {"uri": uri().as_str()}, "position": position});
    let check = |json: &mut JsonSession| {
        for (needle, offset, expected) in [("Basic.temp", 6, "Allocator"), ("exit(1)", 0, "s32")] {
            let position = at_nth(text, needle, 0, offset);
            let found = request(json, "textDocument/hover", params(position));

            assert!(
                found["contents"]["value"]
                    .as_str()
                    .is_some_and(|value| value.contains(expected)),
                "{needle}: {found}"
            );
            let found = request(json, "textDocument/definition", params(position));

            assert!(
                found
                    .as_array()
                    .is_some_and(|locations| !locations.is_empty()),
                "{needle}: {found}"
            );
        }

        let position = at_nth(text, "Basic.exit", 0, 6);

        assert!(!request(json, "textDocument/hover", params(position)).is_null());
    };

    check(&mut json);
    let start = at_nth(text, "Basic.temp", 0, 6);
    let end = at_nth(text, "Basic.temp", 0, 10);

    notify(
        &mut json,
        "textDocument/didChange",
        serde_json::json!({
            "textDocument": {"uri": uri().as_str(), "version": 2},
            "contentChanges": [{"range": Range {start, end}, "text": "te"}]
        }),
    );
    let completion = request(
        &mut json,
        "textDocument/completion",
        params(Position {
            line: start.line,
            character: start.character + 2,
        }),
    );

    assert!(
        completion["items"]
            .as_array()
            .is_some_and(|items| items.iter().any(|item| item["label"] == "temp")),
        "{completion}"
    );
    let messages = notify(
        &mut json,
        "textDocument/didChange",
        serde_json::json!({
            "textDocument": {"uri": uri().as_str(), "version": 3},
            "contentChanges": [{"range": Range {start, end: Position {
                line: start.line, character: start.character + 2,
            }}, "text": "temp"}]
        }),
    );

    for message in messages {
        if message["method"] == "textDocument/publishDiagnostics" {
            for diagnostic in message["params"]["diagnostics"].as_array().unwrap() {
                assert_ne!(diagnostic["severity"], 1, "{diagnostic}");
            }
        }
    }

    check(&mut json);
}

const CONSTANTS: &str = r#"Point :: struct { x: int; y: int; }
Kind :: enum { ONE; TWO; }
Alias :: Point;
CUBE_SECONDS :: 60.0;
COUNT :: 3;
NAME :: "cube";
ORIGIN :: Point.{1, 2};
LATER :: #run twice(4);
TYPED : float : 1.0;
HOOK :: #code a + b;
twice :: (n: int) -> int { return n * 2; }
main :: () {
    LOCAL :: 7;
    n := LOCAL + COUNT;
}
"#;

#[test]
fn inlay_hints_type_value_constants_between_the_colons() {
    let mut s = session();

    s.open(uri(), 1, CONSTANTS.into()).unwrap();
    let hints = s.inlay_hints(&uri(), everything(CONSTANTS)).unwrap();
    let between = |name: &str| {
        let hint = hints
            .iter()
            .find(|h| h.position == at_nth(CONSTANTS, &format!("{name} ::"), 0, name.len() + 2))
            .unwrap_or_else(|| panic!("no hint for {name}: {hints:?}"));

        assert_eq!(hint.kind, Some(InlayHintKind::Type));
        assert!(hint.padding_left && hint.padding_right, "{hint:?}");
        hint
    };
    let seconds = between("CUBE_SECONDS");

    assert_eq!(seconds.label, "float64");
    let edit = seconds.text_edit.as_ref().expect("an edit");

    assert_eq!(edit.new_text, " float64 ");
    assert_eq!(
        (edit.range.start, edit.range.end),
        (seconds.position, seconds.position)
    );
    assert_eq!(between("COUNT").label, "s64");
    assert_eq!(between("NAME").label, "string");
    assert_eq!(between("ORIGIN").label, "Point");
    assert_eq!(between("LATER").label, "s64");
    assert_eq!(between("LOCAL").label, "s64");

    // Types, procedures, `#code` and constants that already name their type have none.
    for name in ["Point", "Kind", "Alias", "TYPED", "HOOK", "twice", "main"] {
        let line = CONSTANTS.lines().position(|l| l.starts_with(name)).unwrap() as u32;

        assert!(
            !hints
                .iter()
                .any(|h| h.position.line == line && h.kind == Some(InlayHintKind::Type)),
            "{name}: {hints:?}"
        );
    }
}

const AGGREGATES: &str = r#"Color :: enum { RED; GREEN; BLUE; }
Flags :: enum_flags { READ; WRITE; EXEC; }
Point :: struct { x: s64; y: s64; }
Shape :: struct {
    name: string;
    origin: Point;
    color: Color;
    perms: Flags;
    ratio: float64;
}
make :: () -> Shape {
    return .{"box", .{1, 2}, .GREEN, .READ | .EXEC, 2.5};
}
SHAPE :: #run make();
main :: () {}
"#;

/// The hover shows an aggregate the way the compile-time debugger's Variables view does: both
/// use `jaic::interp::inspect`, and `locals_show_every_kind_of_value_with_its_type`
/// (`jaic-cli`'s `debug_compile_time` tests) expects this very text.
#[test]
fn a_run_result_that_is_a_struct_reads_like_a_debugger_variable() {
    let mut s = session();

    s.open(uri(), 1, AGGREGATES.into()).unwrap();

    let run = hover(&s, at_nth(AGGREGATES, "#run make", 0, 2));

    assert_eq!(
        run,
        "#run = {name = \"box\", origin = {x = 1, y = 2}, color = GREEN, perms = READ | EXEC, ratio = 2.5}: Shape"
    );
}
