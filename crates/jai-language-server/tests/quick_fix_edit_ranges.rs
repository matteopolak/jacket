//! The edits of a quick fix or of `source.fixAll.jailint` replace only what they change: an editor
//! puts the cursor back by the ranges of an applied edit, so a range that reaches the start of
//! the file moves the cursor there on undo.
//!
//! Ours: the ranges of the text edits of the code actions of lints and compiler suggestions.
use jai_language_server::{Position, Range};
use test_support::lsp::server::{Action, Doc, Edit, Setup, applied};
use test_support::lsp::text_in_range;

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

/// The bytes of `text` before `at`.
fn byte(text: &str, at: Position) -> usize {
    let start = Position {
        line: 0,
        character: 0,
    };

    text_in_range(
        text,
        Range {
            start,
            end: at,
        },
    )
    .len()
}

/// The lines of `before` that differ from `after`, as a range of line numbers: what is left
/// when the lines both share at the start and at the end are trimmed.
fn changed_lines(before: &str, after: &str) -> (usize, usize) {
    let old: Vec<&str> = before.lines().collect();
    let new: Vec<&str> = after.lines().collect();
    let limit = old.len().min(new.len());
    let head = (0..limit).take_while(|&i| old[i] == new[i]).count();
    let tail = (0..limit - head)
        .take_while(|&i| old[old.len() - 1 - i] == new[new.len() - 1 - i])
        .count();

    (head, old.len() - tail)
}

/// Every edit of `action` lies in the lines that change, and together they replace at most
/// `budget` bytes of the old text.
#[track_caller]
fn assert_minimal(doc: &Doc, action: &Action, budget: usize) {
    let text = doc.text();
    let edits = edits_of(action, doc);
    let (first, last) = changed_lines(text, &applied(text, edits));
    let mut replaced = 0;

    for e in edits {
        let Range {
            start,
            end,
        } = e.range;

        assert!(
            start.line as usize + 1 >= first && end.line as usize <= last + 1,
            "{:?} has an edit at {start:?}..{end:?}, but lines {first}..{last} change: {edits:?}",
            action.title
        );
        replaced += byte(text, end) - byte(text, start);
    }

    assert!(
        replaced <= budget,
        "{:?} replaces {replaced} bytes of the old text: {edits:?}",
        action.title
    );
}

/// `text`, checked, and the code actions offered at `cursor`, of the kinds in `only`.
#[track_caller]
fn actions(text: &str, cursor: &str, only: Option<&str>) -> (Doc, Vec<Action>) {
    let (mut server, main) = Setup::stdlib().open(text);

    let _ = server.diagnostics(&main);
    let only = only.map(|kind| vec![kind]);
    let list = server.code_actions_in(&main, main.range(cursor), only.as_deref());

    (main, list)
}

#[track_caller]
fn titled<'a>(list: &'a [Action], title: &str) -> &'a Action {
    list.iter()
        .find(|a| a.title == title)
        .unwrap_or_else(|| panic!("no {title:?} in {list:?}"))
}

/// A file whose first lines are far from the declaration, so an edit from offset 0 shows.
const PRIVATE: &str = "#import \"Basic\";

run :: () -> int {
    return 1;
}

#scope_file

// Not used by anything.
helper :: (n: int) -> int {
    return n * 2;
}

kept :: () -> int {
    return 3;
}

#scope_export

main :: () {
    print(\"%\\n\", run() + kept());
}
";

#[test]
fn exporting_edits_only_the_lines_around_the_declaration() {
    let (main, list) = actions(PRIVATE, "|helper ::", None);
    let export = titled(&list, "Export `helper` with `#scope_export`");

    assert_minimal(&main, export, "#scope_file".len());
    assert_eq!(edits_of(export, &main).len(), 2);
}

#[test]
fn deleting_edits_only_the_declaration_and_its_comment() {
    let (main, list) = actions(PRIVATE, "|helper ::", None);
    let delete = titled(&list, "Delete the unused `helper`");

    assert_minimal(
        &main,
        delete,
        "// Not used by anything.\nhelper :: (n: int) -> int {\n    return n * 2;\n}\n\n".len(),
    );
}

#[test]
fn an_export_without_a_directive_above_inserts_before_the_declaration() {
    let text = "#import \"Basic\";

#scope_file

used :: () -> int { return 1; }

helper :: (n: int) -> int {
    return n * 2;
}

main :: () {
    print(\"%\\n\", used());
}
";
    let (main, list) = actions(text, "|helper ::", None);
    let export = titled(&list, "Export `helper` with `#scope_export`");

    assert_minimal(&main, export, 0);
}

#[test]
fn a_comparison_fix_edits_only_the_operator() {
    let text = "main :: () {\n    x := 1;\n    if x = 1 {\n        x = 2;\n    }\n}\n";
    let (main, list) = actions(text, "|if x = 1", None);

    assert_minimal(&main, titled(&list, "Replace `=` with `==`"), 1);
}

#[test]
fn an_increment_fix_edits_only_the_operator() {
    let text = "main :: () {\n    x := 1;\n    x++;\n}\n";
    let (main, list) = actions(text, "|x++", None);

    assert_minimal(&main, titled(&list, "Replace `++` with `+= 1`"), 2);
}

#[test]
fn a_word_operator_fix_edits_only_the_word() {
    let text = "main :: () {\n    a := true;\n    b := false;\n    if a and b {\n        a = b;\n    }\n}\n";
    let (main, list) = actions(text, "|if a and b", None);

    assert_minimal(&main, titled(&list, "Replace `and` with `&&`"), 3);
}

#[test]
fn fix_all_edits_only_the_lines_it_fixes() {
    let text = "#import \"Basic\";\n\
is_ready :: () -> bool { return true; }\n\
main :: () {\n\
    ready := is_ready();\n\
    if ready == true print(\"ready\\n\");\n\
}\n";
    let (main, list) = actions(text, "|ready ==", Some("source.fixAll.jailint"));
    let all = list
        .iter()
        .find(|a| a.kind.as_deref() == Some("source.fixAll.jailint"))
        .expect("a fix-all action");

    assert!(!edits_of(all, &main).is_empty(), "there is a line to fix");
    assert_minimal(&main, all, "ready == true".len());
    assert!(edits_of(all, &main).iter().all(|e| e.range.start.line >= 4));
}

#[test]
fn a_rewritten_statement_keeps_its_body_out_of_the_edits() {
    let text = "#import \"Basic\";\nmain :: () {\n    mode := 1;\n    if mode == {\n        case 1; print(\"loud\\n\");\n    }\n}\n";
    let (main, list) = actions(text, "|if mode", None);
    let action = titled(&list, "Rewrite as an `if`");

    assert!(
        edits_of(action, &main)
            .iter()
            .all(|e| !e.text.contains("print")),
        "{:?}",
        edits_of(action, &main)
    );
    assert_minimal(&main, action, 25);
    assert_eq!(
        applied(text, edits_of(action, &main)),
        text.replace(
            "if mode == {\n        case 1; print",
            "if mode == 1 {\n        print"
        )
    );
}
