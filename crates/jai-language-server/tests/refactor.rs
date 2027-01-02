//! Refactoring code actions: extract, inline, fill in cases and fields, `ifx` rewrites.

use jai_language_server::Range;
use test_support::lsp::server::{Action, Doc, Edit, Expect::Is, Server, Setup, applied};
use test_support::lsp::{position, text_in_range};

/// The edits `action` makes to `doc`, the one document it must edit.
#[track_caller]
fn edits_of<'a>(action: &'a Action, doc: &Doc) -> &'a [Edit] {
    assert_eq!(
        action.edits.keys().collect::<Vec<_>>(),
        [doc.uri()],
        "{action:?}"
    );
    &action.edits[doc.uri()]
}

/// The refactorings among the code actions for `range`.
#[track_caller]
fn refactorings(server: &mut Server, doc: &Doc, range: Range) -> Vec<Action> {
    server
        .code_actions_in(doc, range, None)
        .into_iter()
        .filter(|a| {
            a.kind.as_ref().is_some_and(|k| k.starts_with("refactor"))
                // On a `#complete` switch's error the fill-in is the error's quick fix.
                || (a.kind.as_deref() == Some("quickfix")
                    && a.title.starts_with("Add missing cases"))
        })
        .collect()
}

/// `text` open, and the refactorings for what `marked` selects: the text between its two `|`,
/// a cursor at its only one, or all of it.
#[track_caller]
fn actions(text: &str, marked: &str) -> (Doc, Vec<Action>) {
    let (mut server, main) = Setup::stdlib().open(text);
    let list = refactorings(&mut server, &main, main.range(marked));

    (main, list)
}

fn titled<'a>(list: &'a [Action], title: &str) -> Option<&'a Action> {
    list.iter().find(|a| a.title.starts_with(title))
}

/// The edited program still compiles.
#[track_caller]
fn compiles(text: &str) {
    let (mut server, main) = Setup::stdlib().open(text);
    let errors: Vec<_> = server
        .diagnostics(&main)
        .into_iter()
        .filter(|d| d.severity == 1)
        .collect();

    assert!(errors.is_empty(), "{text}\n{errors:?}");
}

/// Apply the action `title` for `marked` and return the new text.
#[track_caller]
fn run(text: &str, marked: &str, title: &str) -> String {
    let (main, list) = actions(text, marked);
    let action = titled(&list, title)
        .unwrap_or_else(|| panic!("no {title:?} for {marked:?} in:\n{text}\n{list:?}"));
    let result = applied(text, edits_of(action, &main));

    compiles(&result);
    result
}

#[track_caller]
fn declined(text: &str, marked: &str, title: &str) {
    let (_, list) = actions(text, marked);

    assert!(
        titled(&list, title).is_none(),
        "{title:?} offered for {marked:?} in:\n{text}\n{list:?}"
    );
}

// Extract into variable

const EXTRACT_VARIABLE: &str = "scale :: (a: int, b: int) -> int { return a * b; }
main :: () {
    n := 4;
    total := scale(n + 1, 2) + (n * 3);
    if n > 2 {
        total += scale(n, 3);
    }
}
";

#[test]
fn extracts_an_expression_into_a_variable() {
    let out = run(EXTRACT_VARIABLE, "|n + 1|", "Extract into variable");

    assert_eq!(
        out,
        "scale :: (a: int, b: int) -> int { return a * b; }
main :: () {
    n := 4;
    value := n + 1;
    total := scale(value, 2) + (n * 3);
    if n > 2 {
        total += scale(n, 3);
    }
}
"
    );
}

#[test]
fn extracts_a_parenthesized_operand_and_names_it_after_the_call() {
    let out = run(EXTRACT_VARIABLE, "|(n * 3)|", "Extract into variable");

    assert!(
        out.contains("    value := n * 3;\n    total := scale(n + 1, 2) + value;\n"),
        "{out}"
    );
    let out = run(EXTRACT_VARIABLE, "|scale(n, 3)|", "Extract into variable");

    assert!(
        out.contains("        scale := scale(n, 3);\n        total += scale;\n")
            || out.contains("        scale2 := scale(n, 3);\n        total += scale2;\n"),
        "{out}"
    );
}

#[test]
fn declines_to_extract_what_cannot_move() {
    let text = EXTRACT_VARIABLE;

    // A whole initializer, and text that is not one expression.
    declined(text, "|scale(n + 1, 2) + (n * 3)|", "Extract into variable");
    declined(text, "|n + 1, 2|", "Extract into variable");
}

#[test]
fn declines_to_extract_conditions_that_run_each_time() {
    let text = "main :: () {
    n := 4;
    while n > 0 {
        n -= 1;
    }
    a := n > 1 && n < 9;
    b := ifx n > 3 then n * 2 else n;
}
";

    declined(text, "|n > 0|", "Extract into variable");
    declined(text, "|n < 9|", "Extract into variable");
    declined(text, "|n * 2|", "Extract into variable");
    let out = run(text, "|n > 1|", "Extract into variable");

    assert!(
        out.contains("    value := n > 1;\n    a := value && n < 9;\n"),
        "{out}"
    );
}

// Inline variable

#[test]
fn inlines_a_variable() {
    let text = "main :: () {
    n := 4;
    doubled := n * 2;
    total := doubled + 1;
    other := doubled * doubled;
}
";
    let out = run(text, "do|ubled :=", "Inline variable");

    assert_eq!(
        out,
        "main :: () {
    n := 4;
    total := (n * 2) + 1;
    other := (n * 2) * (n * 2);
}
"
    );
    // From a use, too.
    let out = run(text, "d|oubled + 1", "Inline variable");

    assert!(out.contains("total := (n * 2) + 1;"), "{out}");
}

#[test]
fn inlines_without_parentheses_where_none_are_needed() {
    let text = "show :: (v: int) {}
main :: () {
    n := 4;
    sum := n + 1;
    show(sum);
}
";
    let out = run(text, "s|um :=", "Inline variable");

    assert!(out.contains("    show(n + 1);\n"), "{out}");
    assert!(!out.contains("sum"), "{out}");
}

#[test]
fn declines_to_inline_a_variable_that_changes() {
    let text = "main :: () {
    n := 4;
    count := n * 2;
    count += 1;
    other := count;
}
";

    declined(text, "c|ount :=", "Inline variable");
    let text = "ptr :: (p: *int) {}
main :: () {
    n := 4;
    m := n * 2;
    ptr(*m);
}
";

    declined(text, "|m :=", "Inline variable");
    // A call run twice would do its work twice.
    let text = "next :: () -> int { return 1; }
main :: () {
    a := next();
    b := a + a;
}
";

    declined(text, "|a :=", "Inline variable");
}

#[test]
fn declines_to_inline_a_value_that_would_differ_at_the_use() {
    for text in [
        // A name the value reads is written, or declared again.
        "main :: () {\n    a := 1;\n    x := a;\n    a = 5;\n    b := x;\n}\n",
        "main :: () {\n    a := 1;\n    x := a + 1;\n    {\n        a := 100;\n        b := x + a;\n    }\n}\n",
        "main :: () {\n    a := 1;\n    x := a;\n    for 0..3 {\n        b := x;\n        a += 1;\n    }\n}\n",
        // Memory the value reads is written.
        "P :: struct { a: int; }\nmain :: () {\n    p: P;\n    x := p.a;\n    q := *p;\n    q.a = 5;\n    b := x;\n}\n",
        // A call may change what a global holds.
        "g := 1;\nbump :: () { g += 1; }\nmain :: () {\n    x := g;\n    bump();\n    b := x;\n}\n",
    ] {
        declined(text, "|x :=", "Inline variable");
    }
}

#[test]
fn declines_to_extract_past_a_call_that_runs_first() {
    let text = "n := 0;
next :: () -> int { n += 1; return n; }
two :: (a: int, b: int) {}
main :: () {
    two(next(), next() * 10);
}
";

    declined(text, "|next() * 10|", "Extract into variable");
}

// Fill in missing cases and fields

const KINDS: &str = "Kind :: enum { ONE; TWO; THREE; FOUR; }
describe :: (k: Kind) -> int {
    result := 0;
    if k == {
        case .ONE;
            result = 1;
        case .THREE;
            result = 3;
    }
    return result;
}
";

#[test]
fn missing_cases_name_each_value_once() {
    let text = "E :: enum { A :: 0; B :: 1; ALIAS :: A; C :: 2; OTHER :: C; }
f :: (e: E) {
    if e == {
        case .B;
    }
}
";
    let out = run(text, "i|f e ==", "Add missing cases");

    assert!(
        out.contains("case .A;") && out.contains("case .C;"),
        "{out}"
    );
    assert!(
        !out.contains("ALIAS;\n") && !out.contains("OTHER;\n"),
        "{out}"
    );
}

#[test]
fn fills_in_the_missing_cases_of_an_enum_switch() {
    let out = run(KINDS, "i|f k ==", "Add missing cases");

    assert_eq!(
        out,
        "Kind :: enum { ONE; TWO; THREE; FOUR; }
describe :: (k: Kind) -> int {
    result := 0;
    if k == {
        case .ONE;
            result = 1;
        case .THREE;
            result = 3;
        case .TWO;
        case .FOUR;
    }
    return result;
}
"
    );
}

#[test]
fn missing_cases_go_before_the_default_case() {
    let text = "Kind :: enum { ONE; TWO; THREE; }
f :: (k: Kind) -> int {
    if k == #complete {
        case .TWO; return 2;
        case; return 0;
    }
    return 1;
}
";
    let out = run(text, "|if k", "Add missing cases (2)");

    assert!(
        out.contains(
            "        case .TWO; return 2;\n        case .ONE; #through;\n        case .THREE; #through;\n        case; return 0;\n"
        ),
        "{out}"
    );
}

#[test]
fn offers_no_cases_when_nothing_is_missing_or_the_cursor_is_in_a_case() {
    let full = KINDS.replace(
        "        case .THREE;\n            result = 3;\n",
        "        case .THREE;\n            result = 3;\n        case .TWO; #through;\n        case .FOUR;\n",
    );

    declined(&full, "i|f k ==", "Add missing cases");
    declined(KINDS, "r|esult = 1", "Add missing cases");
}

const POINTS: &str = "Point :: struct { x: int; y: int; name: string; ok: bool; label: *u8; }
main :: () {
    a := Point.{x = 1};
    b := Point.{};
    c := Point.{
        x = 1,
        y = 2,
    };
}
";

#[test]
fn fills_in_missing_struct_fields() {
    let out = run(POINTS, "Poi|nt.{x", "Add missing fields");

    assert!(
        out.contains("    a := Point.{x = 1, y = 0, name = \"\", ok = false, label = null};\n"),
        "{out}"
    );
    let out = run(POINTS, "Point.|{}", "Add missing fields");

    assert!(
        out.contains("    b := Point.{ x = 0, y = 0, name = \"\", ok = false, label = null };\n"),
        "{out}"
    );
    let out = run(POINTS, "|y = 2", "Add missing fields");

    assert!(
        out.contains(
            "        x = 1,\n        y = 2,\n        name = \"\",\n        ok = false,\n        label = null,\n    };\n"
        ),
        "{out}"
    );
}

#[test]
fn declines_to_fill_positional_literals() {
    let text = "Point :: struct { x: int; y: int; }
main :: () {
    a := Point.{1};
}
";

    declined(text, "Poi|nt.{1", "Add missing fields");
}

// ifx <-> if / else

#[test]
fn converts_ifx_to_if_else() {
    let text = "main :: () {
    n := 4;
    big := ifx n > 3 then 10 else 20;
    big = ifx n > 5 then 1 else 2;
}
";
    let out = run(text, "|big := ifx", "Convert ifx to if/else");

    assert_eq!(
        out,
        "main :: () {
    n := 4;
    big: s64;
    if n > 3 {
        big = 10;
    } else {
        big = 20;
    }
    big = ifx n > 5 then 1 else 2;
}
"
    );
    let out = run(text, "|big = ifx", "Convert ifx to if/else");

    assert!(
        out.contains("    if n > 5 {\n        big = 1;\n    } else {\n        big = 2;\n    }\n"),
        "{out}"
    );
}

#[test]
fn converts_ifx_in_a_return() {
    let text = "pick :: (n: int) -> int {
    return ifx n > 3 then 10 else 20;
}
";
    let out = run(text, "|return", "Convert ifx to if/else");

    assert_eq!(
        out,
        "pick :: (n: int) -> int {
    if n > 3 {
        return 10;
    } else {
        return 20;
    }
}
"
    );
}

#[test]
fn converts_if_else_to_ifx() {
    let text = "main :: () {
    n := 4;
    big := 0;
    if n > 3 {
        big = 10;
    } else {
        big = 20;
    }
}
pick :: (n: int) -> int {
    if n > 3 return 10; else return 20;
}
";
    let out = run(text, "|if n > 3 {", "Convert if/else to ifx");

    assert!(
        out.contains("    big = ifx n > 3 then 10 else 20;\n"),
        "{out}"
    );
    let out = run(text, "|if n > 3 return", "Convert if/else to ifx");

    assert!(
        out.contains("    return ifx n > 3 then 10 else 20;\n"),
        "{out}"
    );
}

#[test]
fn declines_to_convert_if_else_that_differs() {
    let text = "main :: () {
    a := 0;
    b := 0;
    n := 4;
    if n > 3 {
        a = 1;
    } else {
        b = 2;
    }
    if n > 3 {
        a = 1;
        b = 1;
    } else {
        a = 2;
    }
}
";

    declined(
        text,
        "|if n > 3 {\n        a = 1;\n    }",
        "Convert if/else to ifx",
    );
    declined(
        text,
        "|if n > 3 {\n        a = 1;\n        b = 1;",
        "Convert if/else to ifx",
    );
}

// Extract into procedure

const EXTRACT_PROCEDURE: &str = "compute :: (base: int, items: []int) -> int {
    sum := 0;
    for items {
        sum += it;
    }
    scaled := sum * base;
    label := \"total\";
    return scaled + label.count;
}
";

#[test]
fn extracts_statements_into_a_procedure() {
    let selection = "|scaled := sum * base;\n    label := \"total\";|";
    let out = run(EXTRACT_PROCEDURE, selection, "Extract into procedure");

    assert_eq!(
        out,
        "compute :: (base: int, items: []int) -> int {
    sum := 0;
    for items {
        sum += it;
    }
    scaled, label := extracted(sum, base);
    return scaled + label.count;
}

extracted :: (sum: s64, base: int) -> s64, string {
    scaled := sum * base;
    label := \"total\";
    return scaled, label;
}
"
    );
}

#[test]
fn an_extracted_result_keeps_a_long_polymorph_argument_in_full() {
    let text = "Row :: struct ($shape: string) { #insert shape; }
make :: () -> Row(\"/// a long doc line for the id column\\nid: s64;\\n\") {
    r: Row(\"/// a long doc line for the id column\\nid: s64;\\n\");
    return r;
}
run :: () {
    row := make();
    print_id(row.id);
}
print_id :: (id: s64) {}
";
    let out = run(text, "|row := make();|", "Extract into procedure");

    assert!(out.contains("a long doc line for the id column"), "{out}");
    assert!(!out.contains('…'), "{out}");
}

#[test]
fn extracts_a_loop_that_uses_a_parameter() {
    let text = "show :: (v: int) {}
run :: (items: []int) {
    for items {
        show(it);
    }
}
";
    let out = run(
        text,
        "|for items {\n        show(it);\n    }|",
        "Extract into procedure",
    );

    assert_eq!(
        out,
        "show :: (v: int) {}
run :: (items: []int) {
    extracted(items);
}

extracted :: (items: []int) {
    for items {
        show(it);
    }
}
"
    );
}

#[test]
fn declines_to_extract_what_cannot_be_a_procedure() {
    let text = "f :: (items: []int) -> int {
    total := 0;
    for items {
        if it < 0 break;
        total += it;
    }
    if total > 9 return total;
    count := 0;
    count += 1;
    return count;
}
";

    // Assigns an outer variable.
    declined(text, "|total += it;|", "Extract into procedure");
    // A `return` that would leave the caller.
    declined(
        text,
        "|if total > 9 return total;|",
        "Extract into procedure",
    );
    // A `break` whose loop is outside the selection.
    declined(text, "|if it < 0 break;|", "Extract into procedure");
    // Half a statement.
    declined(text, "|count := 0;\n    count|", "Extract into procedure");
    // Changes a variable declared before it.
    declined(text, "|count += 1;|", "Extract into procedure");
}

// Whatever is selected, an offered edit leaves a program that parses

#[test]
fn offered_refactorings_always_parse() {
    let dir = test_support::repo::stdlib();
    let mut offered = 0;

    for name in [
        "Autorun/autorun.jai",
        "Default_Metaprogram/default-options.jai",
        "MacOS_Bundler/bundle.jai",
    ] {
        let text = std::fs::read_to_string(dir.join(name)).unwrap();
        let (mut server, main) = Setup::stdlib().open(&text);
        let starts: Vec<usize> = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(i, _)| i + 1))
            .collect();

        for (n, &start) in starts.iter().enumerate() {
            let end = text[start..].find('\n').map_or(text.len(), |i| start + i);
            let last = starts
                .get(n + 2)
                .map_or(text.len(), |&e| e.saturating_sub(1));
            // The line, two lines, and the cursor at the first word.
            let word = start + (text[start..end].len() - text[start..end].trim_start().len());

            for (a, b) in [
                (start, end),
                (start, last.max(end)),
                (word, word),
                (word + 1, end),
            ] {
                let (a, b) = (a.min(b), b);

                if !text.is_char_boundary(a) || !text.is_char_boundary(b) {
                    continue;
                }

                let range = Range {
                    start: position(&text, a),
                    end: position(&text, b),
                };

                for action in server.code_actions_in(&main, range, None) {
                    if !action
                        .kind
                        .as_ref()
                        .is_some_and(|k| k.starts_with("refactor"))
                    {
                        continue;
                    }

                    offered += 1;
                    let result = applied(&text, edits_of(&action, &main));

                    assert!(
                        jaic::parser::parse_file(jaic::source::FileId(0), &result).is_ok(),
                        "{} in {name} at {a}..{b} breaks the program:\n{result}",
                        action.title
                    );
                }
            }
        }
    }

    assert!(offered > 10, "{offered}");
}

const INCOMPLETE: &str = "#import \"Basic\";
Kind :: enum { NOTHING; INDEX; NULL; }
CHOICE :: Kind.NOTHING;
main :: () {
    if #complete CHOICE == {
        case .NOTHING;
            print(\"nothing\\n\");
        case .INDEX;
            three := int.[1, 2, 3];
            index := three.count;
            print(\"%\\n\", three[index]);
    }
}
";

#[test]
fn an_incomplete_switch_keeps_types_and_offers_its_missing_cases() {
    let (mut server, main) = Setup::stdlib().open(INCOMPLETE);

    server.hover(&main, "i|ndex :=").check(&[Is("index: s64")]);
    let hints = server.inlay_hints(&main);

    assert!(hints.iter().any(|(_, label)| label == ": s64"), "{hints:?}");
    // On the error: a preferred quick fix, and no second copy among the refactorings.
    let all = server.code_actions(&main, "C|HOICE ==");
    let fills: Vec<_> = all
        .iter()
        .filter(|a| a.title.starts_with("Add missing cases"))
        .collect();

    assert_eq!(fills.len(), 1, "{all:?}");
    assert_eq!(fills[0].kind.as_deref(), Some("quickfix"));
    assert!(fills[0].preferred);
    assert_eq!(fills[0].diagnostics.len(), 1);
    let fixed = applied(INCOMPLETE, edits_of(fills[0], &main));

    assert!(
        fixed.contains("            print(\"%\\n\", three[index]);\n        case .NULL;\n    }"),
        "{fixed}"
    );
}

/// Every layout of the switch body gets its cases, with the braces rewritten when they share
/// a line with the cases.
#[test]
fn missing_cases_fill_every_switch_shape() {
    const A: &str = "Kind :: enum { ONE; TWO; THREE; }\n";
    let head = |body: &str, sw: &str| {
        format!("{A}f :: (k: Kind) -> int {{\n    {sw}{body}\n    return 1;\n}}\n")
    };
    let all = "\n        case .ONE;\n        case .TWO;\n        case .THREE;\n    }";
    let cases = [
        ("if #complete k == ", "{ }", format!("{{{all}")),
        ("if k == ", "{}", format!("{{{all}")),
        ("if k == ", "{\n    }", format!("{{{all}")),
        (
            "if k == ",
            "{ case .TWO; }",
            "{ case .TWO;\n        case .ONE;\n        case .THREE;\n    }".to_string(),
        ),
        (
            "if k == ",
            "{ case .TWO; case; }",
            "{ case .TWO;\n        case .ONE; #through;\n        case .THREE; #through;\n        case; }"
                .to_string(),
        ),
        (
            "if k == ",
            "{\n        case .TWO; case; }",
            "{\n        case .TWO;\n        case .ONE; #through;\n        case .THREE; #through;\n        case; }"
                .to_string(),
        ),
    ];

    for (sw, body, want) in cases {
        let text = head(body, sw);
        let out = run(&text, "i|f ", "Add missing cases");

        assert_eq!(out, head(&want, sw), "{sw}{body}");
    }
}

/// The incomplete-switch error spans the header (`if #complete x == {`), and the quick fix is
/// offered anywhere in it.
#[test]
fn incomplete_switch_error_spans_the_header() {
    let text = "Kind :: enum { A; B; }\nf :: (k: Kind) {\n    if #complete k == { }\n}\n";
    let (mut server, main) = Setup::stdlib().open(text);
    let diagnostics = server.diagnostics(&main);
    let d = diagnostics
        .iter()
        .find(|d| d.message.starts_with("#complete switch on"))
        .unwrap_or_else(|| panic!("an error: {diagnostics:?}"));

    assert_eq!(d.range, main.range("|if #complete k == {|"));

    for cursor in ["i|f #", "#|complete", "k| ==", "=|= {", "{| }"] {
        let fixes: Vec<_> = server
            .code_actions(&main, cursor)
            .into_iter()
            .filter(|a| {
                a.kind.as_deref() == Some("quickfix") && a.title.starts_with("Add missing cases")
            })
            .collect();

        assert_eq!(fixes.len(), 1, "{cursor}: {fixes:?}");
    }
}

#[test]
fn missing_cases_keep_crlf_and_tabs() {
    let text = "Kind :: enum { ONE; TWO; }\r\nf :: (k: Kind) {\r\n\tif k == { }\r\n}\r\n";
    let out = run(text, "i|f k", "Add missing cases");

    assert_eq!(
        out,
        "Kind :: enum { ONE; TWO; }\r\nf :: (k: Kind) {\r\n\tif k == {\r\n\t\tcase .ONE;\r\n\t\tcase .TWO;\r\n\t}\r\n}\r\n"
    );
}

#[test]
fn missing_cases_for_flags_nested_enums_and_member_values() {
    let text = "Flags :: enum_flags { READ; WRITE; EXEC; }\nf :: (k: Flags) { if k == { } }\n";
    let out = run(text, "i|f k", "Add missing cases (3)");

    assert!(
        out.contains("case .READ;") && out.contains("case .EXEC;"),
        "{out}"
    );
    let text = "Shape :: struct { Kind :: enum { A; B; } }\nf :: (k: Shape.Kind) { if #complete k == { } }\n";
    let out = run(text, "i|f #", "Add missing cases (2)");

    assert!(
        out.contains("case .A;") && out.contains("case .B;"),
        "{out}"
    );
    let text = "Kind :: enum { A; B; }\nP :: struct { kind: Kind; }\nf :: (p: P) {\n    if p.kind == {\n    }\n}\n";
    let out = run(text, "i|f p", "Add missing cases (2)");

    assert!(
        out.contains("        case .A;\n        case .B;\n    }"),
        "{out}"
    );
}

// Minimal edits

/// Every edit of the refactoring replaces text that changes: its old and new text do not begin
/// or end with the same few characters, and an edit that only inserts or only deletes is left as it is.
#[track_caller]
fn assert_irreducible(text: &str, marked: &str, title: &str) {
    let (main, list) = actions(text, marked);
    let action = titled(&list, title).unwrap_or_else(|| panic!("no {title:?}"));

    for e in edits_of(action, &main) {
        let old = text_in_range(text, e.range);
        let new = e.text.as_str();

        if old.is_empty() || new.is_empty() {
            continue;
        }

        let head = old
            .chars()
            .zip(new.chars())
            .take_while(|(a, b)| a == b)
            .count();
        let tail = old
            .chars()
            .rev()
            .zip(new.chars().rev())
            .take_while(|(a, b)| a == b)
            .count();

        assert!(head < 4 && tail < 4, "{title}: {e:?}");
    }
}

#[test]
fn refactorings_edit_only_what_they_change() {
    let ifx = "main :: () {\n    n := 4;\n    big := ifx n > 3 then 10 else 20;\n}\n";
    let if_else = "main :: () {\n    n := 4;\n    big := 0;\n    if n > 3 {\n        big = 10;\n    } else {\n        big = 20;\n    }\n}\n";
    let inline = "main :: () {\n    n := 4;\n    doubled := n * 2;\n    total := doubled + 1;\n}\n";
    let procedure = "|scaled := sum * base;\n    label := \"total\";|";

    assert_irreducible(EXTRACT_VARIABLE, "|n + 1|", "Extract into variable");
    assert_irreducible(inline, "do|ubled :=", "Inline variable");
    assert_irreducible(KINDS, "i|f k ==", "Add missing cases");
    assert_irreducible(POINTS, "Poi|nt.{x", "Add missing fields");
    assert_irreducible(ifx, "|big := ifx", "Convert ifx to if/else");
    assert_irreducible(if_else, "|if n > 3", "Convert if/else to ifx");
    assert_irreducible(EXTRACT_PROCEDURE, procedure, "Extract into procedure");
}

// Extract into variable: the value keeps the type it has where it is.

const TYPED: &str = "Color :: enum { RED; GREEN; }
SIZE :: 200;
narrow :: (v: u8) {}
paint :: (c: Color) {}
wide :: (v: float64) {}
plain :: (v: int) {}
many :: (v: ..u8) {}
total :: () -> u16 {
    return 300;
}
main :: () {
    n: u8 = 1;
    narrow(200);
    narrow(SIZE);
    paint(.GREEN);
    wide(0.5);
    plain(12);
    many(7, 8);
    n = 250;
    m := n + 9;
}
";

#[test]
fn an_extracted_value_is_declared_with_the_type_of_its_place() {
    for (marked, declaration) in [
        ("narrow(|200|);", "value: u8 = 200;"),
        ("narrow(|SIZE|);", "value: u8 = SIZE;"),
        ("paint(|.GREEN|);", "value: Color = .GREEN;"),
        ("wide(|0.5|);", "value: float64 = 0.5;"),
        ("plain(|12|);", "value := 12;"),
        ("many(7, |8|);", "value: u8 = 8;"),
        ("n = |250|;", "value: u8 = 250;"),
        ("n + |9|;", "value: u8 = 9;"),
        ("return |300|;", "value: u16 = 300;"),
    ] {
        let (main, list) = actions(TYPED, marked);
        let action = titled(&list, "Extract into variable")
            .unwrap_or_else(|| panic!("{marked}: not offered"));
        let out = applied(TYPED, edits_of(action, &main));

        compiles(&out);

        assert!(out.contains(declaration), "{marked}: {out}");
    }
}

/// The variable assigned to is the one in scope, not the last one of that name above.
#[test]
fn an_extracted_value_has_the_type_of_the_variable_in_scope() {
    let text = "main :: () {
    n: u8 = 1;
    {
        n: u16 = 2;
        n += 1;
    }
    n = 250;
}
other :: (n: u8) {
    {
        n: u32 = 7;
        n = 70000;
    }
}
";

    for (marker, declaration) in [
        ("= |250|", "value: u8 = 250;"),
        ("|70000|", "value: u32 = 70000;"),
    ] {
        let out = run(text, marker, "Extract into variable");

        assert!(out.contains(declaration), "{marker}: {out}");
    }
}

#[test]
fn a_number_whose_type_nothing_says_is_not_extracted() {
    let text = "S :: struct { a: u8; }\nmain :: () {\n    s: S;\n    s.a = 200;\n}\n";

    declined(text, "|200|", "Extract into variable");
}

#[test]
fn missing_fields_are_only_those_with_a_value_to_write() {
    let text = "T :: enum {}\nS :: struct {\n    a: int;\n    fixed: [4] int;\n    grows: [..] int;\n    view: [] int;\n    anything: Any;\n    kind: Type;\n}\nmain :: () {\n    s := S.{a = 1};\n}\n";
    let out = run(text, "S.{|", "Add missing fields");

    assert!(out.contains("view = .[]"), "{out}");
    assert!(out.contains("S.{a = 1, view = .[]}"), "{out}");
    assert!(!out.contains("---"), "{out}");
}

#[test]
fn an_ifx_that_reads_the_name_it_declares_over_is_left_alone() {
    let text =
        "main :: () {\n    x := 1;\n    {\n        x := ifx x > 0 then x + 1 else 0;\n    }\n}\n";

    declined(text, "x := i|fx", "Convert ifx to if/else");
}

#[test]
fn a_procedure_is_not_extracted_from_under_a_using() {
    let text = "S :: struct { a: int; }\nmain :: () {\n    s: S;\n    using s;\n    a += 1;\n}\n";

    declined(text, "|a += 1;|", "Extract into procedure");
}

#[test]
fn declines_to_inline_into_a_defer_that_runs_after_a_write() {
    for text in [
        "show :: (v: int) {}\nmain :: () {\n    a := 1;\n    x := a;\n    defer show(x);\n    a = 5;\n}\n",
        "show :: (v: int) {}\nmain :: () {\n    a := 1;\n    x := a;\n    {\n        defer {\n            show(x);\n        }\n        a += 1;\n    }\n}\n",
    ] {
        declined(text, "|x :=", "Inline variable");
    }

    // Nothing is written after it: the value is the same when the block ends.
    let text =
        "show :: (v: int) {}\nmain :: () {\n    a := 1;\n    x := a;\n    defer show(x);\n}\n";
    let out = run(text, "|x :=", "Inline variable");

    assert!(out.contains("    defer show(a);\n"), "{out}");
}

#[test]
fn declines_to_inline_under_a_loop_that_names_what_the_value_reads() {
    for text in [
        "main :: () {\n    i := 10;\n    x := i + 1;\n    for i: 0..3 {\n        b := x;\n    }\n}\n",
        "main :: () {\n    xs: [2] int;\n    n := 10;\n    x := n + 1;\n    for value, n: xs {\n        b := x;\n    }\n}\n",
    ] {
        declined(text, "|x :=", "Inline variable");
    }
}

#[test]
fn declines_to_extract_what_a_loop_by_pointer_writes_into() {
    let text = "main :: () {
    xs: [3] int;
    for *xs {
        it.* = 1;
    }
}
";

    declined(text, "for *|xs|", "Extract into variable");
    let text = "S :: struct { items: [3] int; }
main :: () {
    s: S;
    for *s.items {
        it.* = 1;
    }
}
";

    declined(text, "for *|s.items|", "Extract into variable");
    declined(text, "for *|s|.items", "Extract into variable");
}

#[test]
fn declines_to_rewrite_over_a_comment_it_would_drop() {
    let ifx = "main :: () {\n    n := 4;\n    big: bool;\n    big = ifx n > 3 /* why */ then true else false;\n}\n";

    declined(ifx, "|big = ifx", "Convert ifx to if/else");
    let branches = "main :: () {\n    n := 4;\n    a: int;\n    if n > 3 {\n        // the big ones\n        a = 1;\n    } else {\n        a = 2;\n    }\n}\n";

    declined(branches, "|if n", "Convert if/else to ifx");
    let inline = "main :: () {\n    n := 4;\n    doubled := /* twice */ n * 2;\n    total := doubled + 1;\n}\n";

    declined(inline, "|doubled :=", "Inline variable");
    let fill = "P :: struct { x: int; y: int; }\nmain :: () {\n    p := P.{ /* later */ };\n}\n";

    declined(fill, "P.|{ ", "Add missing fields");
    let parens = "main :: () {\n    n := 4;\n    total := 2 * (/* sum */ n + 1);\n}\n";

    declined(parens, "|(/* sum */ n + 1)|", "Extract into variable");
}

#[test]
fn rewrites_keep_the_comments_that_travel_with_their_code() {
    let text = "main :: () {\n    n := 4;\n    doubled := n * /* twice */ 2;\n    total := doubled + 1;\n}\n";
    let out = run(text, "|doubled :=", "Inline variable");

    assert!(out.contains("(n * /* twice */ 2) + 1;"), "{out}");
}
