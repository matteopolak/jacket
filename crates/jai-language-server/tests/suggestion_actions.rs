//! Every suggestion of a compile error or warning becomes a quick fix, and the notes and help
//! of the diagnostic reach the editor. See `crates/jai-language-server/src/lib.rs`.
use test_support::lsp::server::{Action, Diagnostic, Doc, Edit, Server, Setup, applied};

/// The quick fixes the editor offers at `cursor` in `doc`.
#[track_caller]
fn quick_fixes(server: &mut Server, doc: &Doc, cursor: &str) -> Vec<Action> {
    server
        .code_actions(doc, cursor)
        .into_iter()
        .filter(|a| a.kind.as_deref() == Some("quickfix"))
        .collect()
}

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

fn only_check(fixes: Vec<Action>) -> Vec<Action> {
    fixes
        .into_iter()
        .filter(|a| a.diagnostics.iter().all(|d| d.code == "check"))
        .collect()
}

fn titles(fixes: &[Action]) -> Vec<&str> {
    fixes.iter().map(|a| a.title.as_str()).collect()
}

#[test]
fn a_second_error_gets_its_own_quick_fixes() {
    // Two procedures that fail independently: the compile reports both.
    let text = "first :: () {\n    print(\"a\\n\");\n}\nsecond :: () {\n    x := log(2.0);\n}\nmain :: () {}\n";
    let (mut server, main) = Setup::stdlib().open(text);

    let diagnostics = server.diagnostics(&main);
    let errors = diagnostics
        .iter()
        .filter(|d| d.code == "check" && d.severity == 1)
        .count();

    assert!(errors >= 2, "expected two check errors: {diagnostics:?}");
    let first = quick_fixes(&mut server, &main, "print(\"a");

    assert_eq!(first.len(), 1, "{first:?}");
    assert_eq!(first[0].title, "Add `#import \"Basic\";`");
    assert!(first[0].preferred);
    // `log` is declared by more than one module: each is offered, none preferred.
    let second = quick_fixes(&mut server, &main, "log(2.0)");

    assert_eq!(
        titles(&second),
        [
            "Add `#import \"Basic\";`",
            "Add `#import \"Math\";`",
            "Add `#import \"Extensions/Testing\";`",
            "Add `#import \"Extensions/Linear\";`"
        ],
        "{second:?}"
    );
    assert!(second.iter().all(|a| !a.preferred));
}

#[test]
fn a_warning_gets_quick_fixes() {
    let text = "main :: () {\n    return;\n    x := 1;\n    y := 2;\n}\n";
    let (mut server, main) = Setup::stdlib().open(text);

    let warnings: Vec<_> = server
        .diagnostics(&main)
        .into_iter()
        .filter(|d| d.severity == 2 && d.code == "check")
        .collect();

    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].message.contains("never reached"));
    // The linter has a fix of its own for the unused variable there.
    let fixes = only_check(quick_fixes(&mut server, &main, "x := 1"));

    assert_eq!(fixes.len(), 1, "{fixes:?}");
    assert_eq!(fixes[0].title, "Remove the statements that can not run");
    // A guess about what the author meant, so it is never the preferred fix.
    assert!(!fixes[0].preferred);
    assert_eq!(fixes[0].diagnostics, warnings);
    let edits = edits_of(&fixes[0], &main);

    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0].text, "");
    assert_eq!(edits[0].range.start, main.position("x := 1"));
    assert_eq!(edits[0].range.end, main.position("y := 2;|"));
}

#[test]
fn a_name_a_namespaced_import_exports_gets_quick_fixes_that_use_the_import() {
    let text = "M :: #import \"Math\";\nmain :: () {\n    x := sqrt(2.0);\n}\n";
    let (mut server, main) = Setup::stdlib().open(text);

    let fixes = quick_fixes(&mut server, &main, "sqrt");

    // No second `#import "Math"`: the module is imported, under `M`.
    assert_eq!(
        titles(&fixes),
        ["Write `M.sqrt`", "Add `using M;`"],
        "{fixes:?}"
    );
    assert!(fixes[0].preferred);
    assert!(!fixes[1].preferred);
    let edits = edits_of(&fixes[0], &main);

    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0].text, "M.");
    assert_eq!(edits[0].range.start, main.position("sqrt"));
    assert_eq!(edits[0].range.end, edits[0].range.start);
    let edits = edits_of(&fixes[1], &main);

    assert_eq!(edits[0].text, "\nusing M;");
    assert_eq!(edits[0].range.start, main.position("\"Math\";|"));
}

#[test]
fn help_and_notes_reach_the_editor_in_the_message() {
    let text = "main :: () {\n    return;\n    x := 1;\n}\n";
    let (mut server, main) = Setup::stdlib().open(text);

    let diagnostics = server.diagnostics(&main);
    let warning = diagnostics.iter().find(|d| d.severity == 2).unwrap();

    // A suggestion's title and a plain help line, each as a `help:` line.
    assert_in_order(
        &warning.message,
        &[
            "never reached",
            "\nhelp: remove the statements that can not run",
            "\nhelp: remove it, or the `return` before it",
        ],
    );
}

#[test]
fn a_located_note_is_related_information() {
    let text = "main :: () {\n    x := 1;\n    x := 2;\n}\n";
    let (mut server, main) = Setup::stdlib().open(text);

    let diagnostics = server.diagnostics(&main);
    let redeclared = diagnostics
        .iter()
        .find(|d| d.code == "check" && !d.related.is_empty())
        .unwrap_or_else(|| panic!("a note with a place: {diagnostics:?}"));
    let note = &redeclared.related[0];

    assert_eq!(note.0.uri, main.uri());
    assert_eq!(note.0.range.start, main.position("x := 1"));
    // A note with a place is not repeated in the message.
    assert!(!redeclared.message.contains(&note.1), "{redeclared:?}");
}

#[track_caller]
fn assert_in_order(text: &str, needles: &[&str]) {
    let mut rest = text;

    for needle in needles {
        match rest.find(needle) {
            Some(at) => rest = &rest[at + needle.len()..],
            None => panic!("expected {needle:?} (in this order) in:\n{text}"),
        }
    }
}

#[test]
fn a_conversion_error_offers_the_cast_as_a_quick_fix() {
    let text = "main :: () {\n    a: s64 = 3;\n    b: s32 = a;\n}\n";
    let (mut server, main) = Setup::stdlib().open(text);

    let fixes = quick_fixes(&mut server, &main, "a;");

    assert_eq!(fixes.len(), 1, "{fixes:?}");
    assert_eq!(fixes[0].title, "Convert with `cast(s32)`");
    // A cast can drop bits: the editor does not apply it by itself.
    assert!(!fixes[0].preferred);
    let edits = edits_of(&fixes[0], &main);

    assert_eq!(edits.len(), 1);
    // Only the cast is inserted; the operand stays.
    assert_eq!(edits[0].text, "cast(s32) ");
    assert_eq!(edits[0].range, main.range("|a;"));
}

#[test]
fn an_enum_value_out_of_range_offers_to_widen_the_enum() {
    let text = "E :: enum u8 { A :: 300; }\nmain :: () {}\n";
    let (mut server, main) = Setup::stdlib().open(text);

    let fixes = quick_fixes(&mut server, &main, "300");

    assert_eq!(fixes.len(), 1, "{fixes:?}");
    assert_eq!(fixes[0].title, "Widen the enum to `u16`");
    // The widened type is a guess about what the author wants.
    assert!(!fixes[0].preferred);
    let edits = edits_of(&fixes[0], &main);

    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0].text, "u16");
    assert_eq!(edits[0].range, main.range("|u8|"));
}

#[test]
fn a_syntax_error_offers_its_suggestion_as_a_quick_fix() {
    let text = "main :: () {\n    x := 1\n    y := 2;\n}\n";
    let (mut server, main) = Setup::stdlib().open(text);

    let parse_errors: Vec<Diagnostic> = server
        .diagnostics(&main)
        .into_iter()
        .filter(|d| d.code == "parser")
        .collect();

    assert_eq!(parse_errors.len(), 1, "{parse_errors:?}");
    // The error blames the last token of the line, the `1`.
    let fixes = quick_fixes(&mut server, &main, "1\n");

    assert_eq!(fixes.len(), 1, "{fixes:?}");
    assert_eq!(fixes[0].title, "Insert `;`");
    // The statement ends there for certain, so the editor may apply it on its own.
    assert!(fixes[0].preferred);
    assert_eq!(fixes[0].diagnostics, parse_errors);
    let edits = edits_of(&fixes[0], &main);

    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0].text, ";");
    assert_eq!(edits[0].range, main.range("1|\n"));
}

#[test]
fn a_lexical_error_offers_its_suggestion_as_a_quick_fix() {
    let text = "main :: () {\n    s := \"a\\qb\";\n}\n";
    let (mut server, main) = Setup::stdlib().open(text);

    let fixes = quick_fixes(&mut server, &main, "\\q");

    assert_eq!(fixes.len(), 1, "{fixes:?}");
    assert_eq!(fixes[0].title, "Escape the backslash");
    assert!(!fixes[0].preferred);
    let edits = edits_of(&fixes[0], &main);

    // Only the backslash is doubled.
    assert_eq!(edits[0].text, "\\");
}

#[test]
fn a_format_argument_warning_offers_to_remove_the_extra_argument() {
    let text = "#import \"Basic\";\nmain :: () {\n    print(\"done\\n\", 1);\n}\n";
    let (mut server, main) = Setup::stdlib().open(text);

    let fixes = only_check(quick_fixes(&mut server, &main, "print("));

    assert_eq!(fixes.len(), 1, "{fixes:?}");
    assert_eq!(fixes[0].title, "Remove the extra argument");
    assert!(!fixes[0].preferred);
    let edits = edits_of(&fixes[0], &main);

    assert_eq!(edits[0].text, "");
    assert_eq!(edits[0].range.start, main.position(", 1"));
}

/// Apply the quick fix `title` offered at `cursor` in `text`, and check what it leaves compiles.
#[track_caller]
fn fixed_by(text: &str, cursor: &str, title: &str) -> String {
    let (mut server, main) = Setup::stdlib().open(text);

    let _ = server.diagnostics(&main);
    let list = quick_fixes(&mut server, &main, cursor);
    let action = list
        .iter()
        .find(|a| a.title == title)
        .unwrap_or_else(|| panic!("no {title:?} in {list:?}"));
    let fixed = applied(text, edits_of(action, &main));
    let (mut server, main) = Setup::stdlib().open(&fixed);
    let diagnostics = server.diagnostics(&main);
    let errors = diagnostics.iter().filter(|d| d.severity == 1).count();

    assert_eq!(
        errors, 0,
        "the fixed text has an error:\n{fixed}\n{diagnostics:?}"
    );
    fixed
}

// A syntax error is blamed on the first token of its line, so the markers below are the
// start of the statement.
#[test]
fn and_and_or_become_the_operators() {
    let text = "main :: () {\n    a := true;\n    b := false;\n    if a and b {\n        a = b;\n    }\n}\n";
    let fixed = fixed_by(text, "if a and b", "Replace `and` with `&&`");

    assert_eq!(fixed, text.replace(" and ", " && "));
}

#[test]
fn an_assignment_in_a_condition_becomes_a_comparison() {
    let text = "main :: () {\n    x := 1;\n    if x = 1 {\n        x = 2;\n    }\n}\n";

    assert_eq!(
        fixed_by(text, "if x = 1", "Replace `=` with `==`"),
        text.replace("x = 1", "x == 1")
    );
    let text = "main :: () {\n    x := 1;\n    while x = 1 {\n        x += 1;\n    }\n}\n";

    assert_eq!(
        fixed_by(text, "while x = 1", "Replace `=` with `==`"),
        text.replace("x = 1", "x == 1")
    );
}

#[test]
fn an_increment_becomes_a_compound_assignment() {
    let text = "main :: () {\n    x := 1;\n    x++;\n}\n";

    assert_eq!(
        fixed_by(text, "x++", "Replace `++` with `+= 1`"),
        text.replace("x++", "x += 1")
    );
}

#[test]
fn a_statement_after_push_context_is_put_in_braces() {
    let text = "run :: () {}\nmain :: () {\n    c := context;\n    push_context c run();\n}\n";
    let fixed = fixed_by(
        text,
        "run();",
        "Put the statement in braces: `push_context c { statement; }`",
    );

    assert_eq!(fixed, text.replace("c run();", "c { run(); }"));
}

#[test]
fn place_becomes_overlay() {
    let text = "S :: struct {\n    a: u16;\n    #place a;\n    b: float64;\n}\nmain :: () {\n    s: S;\n    s.b = 1;\n}\n";
    let fixed = fixed_by(text, "#place", "Write `#overlay(a)`");

    assert_eq!(fixed, text.replace("#place a;", "#overlay(a)"));
}

#[test]
fn a_misspelled_file_name_in_a_load_is_corrected() {
    let text = "#load \"helpr.jai\";\nmain :: () { help(); }\n";
    let mut server = Setup::stdlib()
        .project(&[("main.jai", text), ("helper.jai", "help :: () {}\n")])
        .start();
    let main = server.open_disk("main.jai");

    let _ = server.diagnostics(&main);
    let list = server.code_actions(&main, "helpr");
    let action = list
        .iter()
        .find(|a| a.title == "Replace with `helper.jai`")
        .unwrap_or_else(|| panic!("{list:?}"));

    assert_eq!(
        applied(text, edits_of(action, &main)),
        "#load \"helper.jai\";\nmain :: () { help(); }\n"
    );
}
