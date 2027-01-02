//! Completion, signature help and hovers over polymorphs, baked procedures and other targets.
use jai_language_server::{Position, Range};
use test_support::lsp::cursor;
use test_support::lsp::server::{Completion, Doc, Expect::*, Server, Setup};

use super::{at_nth, session, uri};

/// Complete at the end of `typed` (the text before the cursor) inside `main`, with a
/// `table` array and a `lo`/`hi` pair in scope.
fn complete_in_main(typed: &str) -> Completion {
    let text = format!(
        "#import \"Basic\";\nmain :: () {{\n    table: [8] int;\n    lo := 0;\n    hi := 3;\n    \
         {typed} {{\n        print(\"%\", i);\n    }}\n}}\n"
    );
    let (mut server, main) = Setup::stdlib().open(&text);

    server.completion(&main, format!("{typed}| {{").as_str())
}

/// Where the first definition of what is at `cursor` starts.
#[track_caller]
fn first_start(server: &mut Server, doc: &Doc, cursor: &str) -> Option<Position> {
    server
        .definition(doc, cursor)
        .first()
        .map(|target| target.range.start)
}

#[test]
fn completion_works_inside_range_expressions() {
    for typed in [
        "for i: 0..ta",
        "for i: 0 .. ta",
        "for 0..ta",
        "for i: lo..ta",
        "x := lo..ta",
    ] {
        complete_in_main(typed).check(&["table"], &[]);
    }

    for typed in [
        "for i: 0..table.co",
        "for i: 0 .. table.co",
        "for 0..table.co",
        "for i: lo..table.co",
    ] {
        complete_in_main(typed).check(&["count"], &["table"]);
    }

    // The end of a range also offers the names after it.
    complete_in_main("for i: lo..").check(&["hi"], &[]);
}

#[test]
fn signature_help_for_procedure_typed_variables_and_members() {
    let program = "\
My_Func_Type :: #type (a: int, b: string) -> int;
Holder :: struct { callback: (x: float, y: float) -> float; }
twice :: (n: int, label: string) -> int { return n; }
run :: () {
    f: My_Func_Type = twice;
    s: Holder;
    CALL
}
";

    for (call, label, params, active) in [
        ("f(1, ", "f: (s64, string) -> s64", vec!["s64", "string"], 1),
        (
            "s.callback(1.0, ",
            "callback: (float32, float32) -> float32",
            vec!["float32", "float32"],
            1,
        ),
        ("f(", "f: (s64, string) -> s64", vec!["s64", "string"], 0),
    ] {
        let text = program.replace("CALL", call);
        let (mut server, main) = Setup::stdlib().open(&text);
        let help = server
            .signature_help(&main, format!("{call}|\n").as_str())
            .unwrap_or_else(|| panic!("no signature help for {call}"));

        assert_eq!(help.signatures.len(), 1);
        assert_eq!(help.signatures[0].label, label);
        assert_eq!(help.signatures[0].parameters, params);
        assert_eq!(help.active_parameter, active, "{call}");
    }
}

#[test]
fn hover_of_a_baked_procedure_is_its_remaining_header() {
    let text = "scale_by :: (value: int, factor: int) -> int { return value * factor; }\ndouble_it :: #bake_arguments scale_by(factor = 2);\nmain :: () { x := double_it(4); }\n";
    let header = "#scope_export double_it :: (value: int) -> int";
    let (mut server, main) = Setup::stdlib().open(text);

    server.hover(&main, "do|uble_it ::").check(&[Is(header)]);
    server.hover(&main, "do|uble_it(4").check(&[Is(header)]);
    let help = server
        .signature_help(&main, "double_it(|4")
        .expect("signature help");

    assert_eq!(help.signatures[0].label, header);
}

#[test]
fn names_from_a_using_parameter_hover_and_go_to_it() {
    let text = "#import \"Basic\";\nVec2 :: struct { x: float; y: float; }\nCreature :: struct { name: string; health: int; position: Vec2; }\nreport :: (using creature: Creature) {\n    print(\"% % %\\n\", name, health, position.x);\n}\nmain :: () { report(.{}); }\n";
    let (mut server, main) = Setup::stdlib().open(text);

    server
        .hover(&main, "n|ame, health")
        .check(&[Is("name: string")]);
    server
        .hover(&main, "p|osition.x")
        .check(&[Is("position: Vec2 {\n    x: float32;\n    y: float32;\n}")]);
    let def = server.definition(&main, "n|ame, health");

    assert_eq!(def.len(), 1, "{def:?}");
    assert_eq!(def[0].range.start, main.position("name: string"));
}

/// Names that only the type checker can place: each hovers with its type and goes to its
/// declaration (found by `examples/ide_coverage.rs`).
#[test]
fn a_polymorph_nothing_calls_hovers_with_its_parameters_as_types() {
    let text = r"Value :: struct { n: int; }
convert :: (v: Value, $Target: Type) -> ok: bool, result: Target {
    target: Target;
    count := v.n + 1;
    return count > 0, target;
}
first :: (items: [$N] $T) -> T {
    out := items[0];
    return out;
}
find :: (key: string) -> found := false, index: int = -1 {
    return true, 0;
}
main :: () {
    for < it_index: 0..3 {}
}
";
    let (mut server, main) = Setup::stdlib().open(text);

    for (cursor, want) in [
        ("t|arget: Target", "target: Target"),
        ("c|ount :=", "count: s64"),
        ("|n + 1", "n: s64"),
        ("o|ut :=", "out: T"),
        ("f|ound :=", "found: bool"),
        ("i|ndex: int", "index: s64"),
        ("r|esult: Target", "result: Target"),
    ] {
        server.hover(&main, cursor).check(&[Has(want)]);
    }

    assert_eq!(
        first_start(&mut server, &main, "T|arget;"),
        Some(main.position("Target: Type"))
    );
    // The sketch's errors (`items[0]` of a stand-in `T` is fine, but nothing else is checked
    // against real types) are not the program's.
    assert_eq!(server.diagnostics(&main), []);
}

#[test]
fn a_sketch_carries_on_past_members_of_its_stand_ins() {
    let text = r"Matrix :: struct ($T: Type, $M: int, $N: int) { rows: [M] [N] T; }
Counter :: struct { hits: int; }
describe :: (x: $T, counter: *Counter) -> int {
    label := x.label;
    total := x.size * 2;
    for item: x.items {
        counter.hits += 1;
    }
    if x.ready {
        counter.hits += 2;
    }
    #if OS == .WINDOWS {
        windows_hits := counter.hits;
    } else {
        other_hits := counter.hits;
    }
    #assert size_of(T) == 4;
    missing := x.size + nothing_here;
    after := counter.hits;
    return total;
}
trace :: (m: $M/Matrix) -> M.T {
    first := m.rows[0][0];
    return first;
}
bump :: (counter: *Counter) #expand {
    bumped := counter.hits + 1;
}
main :: () {}
";
    let (mut server, main) = Setup::stdlib().open(text);

    for (cursor, want) in [
        ("l|abel :=", "label: T.label"),
        ("t|otal :=", "total: s64"),
        ("i|tem: x", "item:"),
        ("|hits += 1", "hits: s64"),
        ("|hits += 2", "hits: s64"),
        ("w|indows_hits", "windows_hits: s64"),
        ("o|ther_hits", "other_hits: s64"),
        ("m|issing :=", "missing:"),
        ("a|fter :=", "after: s64"),
        ("f|irst :=", "first:"),
        ("b|umped :=", "bumped: s64"),
    ] {
        server.hover(&main, cursor).check(&[Has(want)]);
    }

    assert_eq!(
        first_start(&mut server, &main, "|hits += 2"),
        Some(main.position("hits: int"))
    );
    assert_eq!(server.diagnostics(&main), []);
}

#[test]
fn baked_names_and_bare_polymorphic_struct_parameters_hover() {
    let text = r"Vector :: struct (T: Type, N: int) { x: T; #if N > 1 { y: T; } }
Vec2 :: #bake_arguments Vector(N = 2);
Vec2f :: Vec2(float32);
scale :: (v: $T, by: int) -> T { return v * by; }
double :: #bake_arguments scale(by = 2);
twice :: #bake_constants scale(T = int);
flatten :: (v: Vec2) -> Vec2f { return .{xx v.x, xx v.y}; }
main :: () {}
";
    let (mut server, main) = Setup::stdlib().open(text);

    for (cursor, want) in [
        ("|N = 2", "N: s64"),
        ("|by = 2", "by: s64"),
        ("|T = int", "T: Type"),
        ("|v.x", "v:"),
        ("|x, xx", "x:"),
        ("|y}", "y:"),
    ] {
        server.hover(&main, cursor).check(&[Has(want)]);
    }

    for (cursor, declaration) in [
        ("|N = 2", "N: int"),
        ("|by = 2", "by: int"),
        ("|T = int", "$|T"),
    ] {
        assert_eq!(
            first_start(&mut server, &main, cursor),
            Some(main.position(declaration)),
            "{cursor}"
        );
    }

    assert_eq!(server.diagnostics(&main), []);
}

#[test]
fn foreign_parameters_and_libraries_hover() {
    let text = r#"libc :: #system_library "libc";
length :: (text: *u8) -> u64 #foreign libc "strlen";
main :: () {}
"#;
    let (mut server, main) = Setup::stdlib().open(text);

    server.hover(&main, "|text:").check(&[Has("text: *u8")]);
    server.hover(&main, "|libc \"strlen").check(&[Has("libc")]);
    assert_eq!(
        first_start(&mut server, &main, "|libc \"strlen"),
        Some(main.position("libc ::"))
    );
}

#[test]
fn code_another_target_compiles_hovers_and_goes_to_definition() {
    let main = r#"#if OS == .WASM {
    #load "web.jai";
    scale :: (by: int) -> int { return by * web_factor(); }
}
main :: () {}
"#;
    let web_text = "web_factor :: () -> int { return 2; }\n";
    let (mut server, doc) = Setup::stdlib().open(main);
    let web = server.open("web.jai", web_text);

    server.hover(&doc, "|by *").check(&[Has("by: s64")]);
    let found = server.definition(&doc, "|web_factor");

    assert_eq!(found.first().map(|d| d.uri.as_str()), Some(web.uri()));
    server.hover(&web, "|int").check(&[Has("int")]);
}

#[test]
fn a_failed_load_leaves_bare_polymorphic_struct_parameters_polymorphic() {
    let text = r#"#load "missing.jai";
Pair :: struct (T: Type) { a: T; b: T; }
swap :: (p: *Pair) { p.a, p.b = p.b, p.a; }
main :: () {}
"#;
    let (mut server, main) = Setup::stdlib().open(text);
    let diagnostics = server.diagnostics(&main);

    assert!(
        diagnostics.iter().all(|d| d.range.start.line == 0),
        "{diagnostics:#?}"
    );
}

#[test]
fn names_outside_plain_expressions_hover_and_go_to_their_declarations() {
    let text = r#"#import "Basic";
Pair :: struct { first: int; second: int; }
Ring :: struct ($N: int) { items: [N] int; }
Countdown :: struct { from: int; }
for_expansion :: (c: Countdown, body: Code, flags: For_Flags) #expand {
    for i: 0..c.from - 1 { `it := c.from - i; `it_index := i; #insert body; }
}
half :: (x: $T) -> T { y: T = x / 2; return y; }
scale :: (x: int, by := 2) -> int { return x * by; }
Callback :: #type (count: int) -> int;
two :: () -> bool, int { return true, 2; }
main :: () {
    p := Pair.{first = 1, second = 2};
    r: Ring(3);
    print("% % % %\n", half(5), scale(1, by = 3), p, r.items.count);
    for value: Countdown.{3} print("%", value);
    for outer: 0..2 { for 0..2 if it == 1 continue outer; }
    ok: bool;
    ok=, n := two();
    log("%", n,, log_level = .VERBOSE);
    byte := cast,trunc(u8) 300;
    print("% %\n", ok, byte);
}
"#;
    let (mut server, main) = Setup::stdlib().open(text);

    for (cursor, want) in [
        ("f|irst = 1", "first: s64"),
        ("b|y = 3", "by: s64"),
        ("i|tems: [N]", "items: [N] int"),
        ("v|alue: Countdown", "value: s64"),
        ("o|uter;", "outer: s64"),
        ("|ok=,", "ok: bool"),
        ("c|ount: int) ->", "count: s64"),
        ("l|og_level", "log_level: Log_Level"),
    ] {
        server.hover(&main, cursor).check(&[StartsWith(want)]);
    }

    server.hover(&main, "t|runc").check(&[Has("Cast flag")]);
    server.hover(&main, "#|expand").check(&[Has("#expand")]);

    for (cursor, declaration) in [
        ("f|irst = 1", "first: int"),
        ("b|y = 3", "by := 2"),
        ("|T = x", "T) -> T"),
        ("o|uter;", "outer: 0"),
    ] {
        assert_eq!(
            first_start(&mut server, &main, cursor),
            Some(main.position(declaration)),
            "{cursor}"
        );
    }
}

#[test]
fn hover_of_a_pointer_constant_leaves_out_its_address() {
    let text = "#import \"Basic\";\nraw :: () -> *void { return alloc(32); }\nnothing :: () -> *void { return null; }\nBLOCK :: #run raw();\nNONE :: #run nothing();\nmain :: () { b := BLOCK; n := NONE; }\n";
    let (mut server, main) = Setup::stdlib().open(text);

    server
        .hover(&main, "B|LOCK ::")
        .check(&[Is("#scope_export BLOCK : *void : ...")]);
    server
        .hover(&main, "N|ONE ::")
        .check(&[Is("#scope_export NONE : *void : null")]);
}

/// What the compile recorded for a call and what a plain scope lookup finds for the same name
/// agree: the cross-check `examples/ide_coverage.rs` runs at every name.
#[test]
fn definition_of_a_call_is_what_the_scope_lookup_finds() {
    let text = r#"#import "Basic";
size :: (v: int) -> int { return v; }
size :: (v: string) -> int { return v.count; }
area :: size;
main :: () {
    a := size(1);
    b := area("x");
    print("%\n", a + b);
}
"#;
    let mut s = session();

    s.open(uri(), 1, text.into()).unwrap();

    for needle in ["size(1", "area(\"", "print("] {
        let at = at_nth(text, needle, 0, 0);
        let scope = s.semantic_scope_targets(&uri(), at).unwrap();
        let scope = scope.unwrap_or_else(|| panic!("{needle}: not a plain name"));

        assert!(!scope.is_empty(), "{needle}: scope found no procedure");
        let definitions = s.definition(&uri(), at).unwrap();

        assert!(!definitions.is_empty(), "{needle}: no definition");

        for target in &definitions {
            assert!(
                scope.iter().any(|(uri, p)| *uri == target.uri.as_str()
                    && p.line == target.range.start.line
                    && p.character == target.range.start.character),
                "{needle}: {target:?} not in {scope:?}"
            );
        }
    }
}

/// The list completion offers at the `|` of `text`, which is closed again.
fn complete_at_bar(server: &mut Server, text: &str) -> Completion {
    let (text, position) = cursor(text);
    let doc = server.open("main.jai", &text);
    let list = server.completion(&doc, position);

    server.close(doc);
    list
}

/// What accepting the item writes, as sent.
fn written(list: &Completion, item: usize) -> &str {
    let sent = list.items[item].sent();

    sent["textEdit"]["newText"]
        .as_str()
        .or_else(|| sent["insertText"].as_str())
        .unwrap_or_else(|| panic!("nothing to write: {sent}"))
}

/// A server for a project whose modules directory holds `module` as `name`.
fn with_module(name: &str, module: &str) -> (Server, String) {
    let path = format!("/mods/modules/{name}/module.jai");
    let environment = test_support::lsp::virtual_environment(
        &[(&path, module), ("/mods/prelude/module.jai", "")],
        &["/mods/modules"],
        Some("/mods/prelude/module.jai"),
    );

    (
        Setup::environment(environment).start(),
        "/mods/main.jai".to_owned(),
    )
}

#[test]
fn completion_offers_the_parameters_of_an_imported_module() {
    let mut server = Setup::stdlib().start();
    // Basic's first list is empty: its parameters are program parameters, in the second list.
    let program = complete_at_bar(&mut server, "#import \"Basic\"()(MEM|);\nmain :: () {}\n");

    assert_eq!(program.labels(), ["MEMORY_DEBUGGER"], "{program:?}");
    assert_eq!(written(&program, 0), "MEMORY_DEBUGGER = ");
    let item = &program.items[0];

    assert!(item.detail.contains("false"), "{:?}", item.detail);
    assert!(
        item.documentation
            .as_deref()
            .is_some_and(|d| d.contains("allocation")),
        "{:?}",
        item.documentation
    );

    // Every parameter not named yet, and nothing else.
    complete_at_bar(
        &mut server,
        "#import \"Basic\"()(MEMORY_DEBUGGER = true, |);\nmain :: () {}\n",
    )
    .check(&["ENABLE_ASSERT"], &["MEMORY_DEBUGGER", "main"]);

    // The first list holds Basic's module parameters, of which there are none: its program
    // parameters are offered, moved to the second list.
    let first = complete_at_bar(&mut server, "#import \"Basic\"(|);\nmain :: () {}\n");

    assert!(!first.items.is_empty());
    assert!(
        first
            .items
            .iter()
            .all(|i| i.insert.as_deref().is_some_and(|t| t.starts_with("()("))),
        "{first:?}"
    );
}

#[test]
fn completion_offers_module_parameters_of_a_project_module() {
    let module = "#module_parameters (WIDTH := 16, $SHAPE: Type = int) (VERBOSE := false);\n";
    let (mut server, main) = with_module("Grid", module);
    let text = "Grid :: #import \"Grid\"(WIDTH = 4, S);\nmain :: () {}\n";
    let mut main = server.open(&main, text);
    let list = server.completion(&main, "S|)");

    assert_eq!(list.labels(), ["SHAPE"], "{list:?}");

    // Typed before an existing `=`: only the name goes in.
    server.replace(
        &mut main,
        "Grid :: #import \"Grid\"()(V = true);\nmain :: () {}\n",
    );
    let list = server.completion(&main, "V| =");

    assert_eq!(list.items.len(), 1, "{list:?}");
    assert_eq!(written(&list, 0), "VERBOSE");
}

#[test]
fn a_program_parameter_typed_in_the_first_list_moves_to_the_second() {
    let mut server = Setup::stdlib().start();
    let text = "#import \"Basic\"(MEM|);\nmain :: () {}\n";
    let list = complete_at_bar(&mut server, text);

    assert_eq!(list.items.len(), 1, "{list:?}");
    let item = &list.items[0];

    assert_eq!(item.label, "MEMORY_DEBUGGER");
    assert_eq!(written(&list, 0), "()(MEMORY_DEBUGGER = ");
    assert_eq!(item.filter_text.as_deref(), Some("(MEMORY_DEBUGGER"));
    // From the `(` to the `)`.
    let column = |character| Position {
        line: 0,
        character,
    };

    assert_eq!(
        item.replace,
        Some(Range {
            start: column(15),
            end: column(19),
        })
    );

    // Beside another argument there is no empty first list to write: not offered.
    let (mut server, main) = with_module("M", "#module_parameters (A := 1) (B := 2);\n");
    let main = server.open(&main, "M :: #import \"M\"(A = 1, );\nmain :: () {}\n");
    let list = server.completion(&main, ", |");

    assert!(list.items.is_empty(), "{list:?}");
}
