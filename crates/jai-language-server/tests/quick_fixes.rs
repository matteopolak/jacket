//! Quick fixes of the lints that have an obvious edit: each is offered with a clear title, and
//! applying it gives the expected text, which still compiles.
//!
//! Ours: which fixes the language server offers for the findings of `jaic`'s own lints.
use test_support::lsp::server::{Action, Setup, applied};

/// The text after applying the action's edits, which are of one document.
fn apply(text: &str, action: &Action) -> String {
    let documents: Vec<_> = action.edits.values().collect();
    let [edits] = documents[..] else {
        panic!("expected the edit of one document: {action:?}");
    };

    applied(text, edits)
}

/// The quick fixes offered on `marker` in `text`, in the order the editor lists them.
fn fixes(text: &str, marker: &str) -> Vec<Action> {
    let (mut server, main) = Setup::stdlib().open(text);

    // The editor has the diagnostics before it asks for the actions on them.
    server.diagnostics(&main);
    server
        .code_actions(&main, marker)
        .into_iter()
        .filter(|a| a.kind.as_deref() == Some("quickfix"))
        .collect()
}

fn titled<'a>(list: &'a [Action], title: &str) -> &'a Action {
    list.iter()
        .find(|a| a.title == title)
        .unwrap_or_else(|| panic!("no {title:?} in {list:?}"))
}

/// The codes of what is published for `text`, and whether it has an error.
fn findings(text: &str) -> (Vec<String>, bool) {
    let (mut server, main) = Setup::stdlib().open(text);
    let all = server.diagnostics(&main);
    let error = all.iter().any(|d| d.severity == 1);

    (all.into_iter().map(|d| d.code).collect(), error)
}

/// `text` has no error and no finding of `rule`.
fn assert_fixed(text: &str, rule: &str) {
    let (rules, error) = findings(text);

    assert!(!error, "the fixed text has an error:\n{text}");
    assert!(
        !rules.iter().any(|r| r == rule),
        "the fixed text still has {rule}:\n{text}"
    );
}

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
fn an_unused_private_declaration_can_be_deleted_with_its_comment() {
    let list = fixes(PRIVATE, "helper");
    let delete = titled(&list, "Delete the unused `helper`");

    assert!(delete.preferred);
    let fixed = apply(PRIVATE, delete);

    assert_eq!(
        fixed,
        "#import \"Basic\";

run :: () -> int {
    return 1;
}

#scope_file

kept :: () -> int {
    return 3;
}

#scope_export

main :: () {
    print(\"%\\n\", run() + kept());
}
"
    );
    assert_fixed(&fixed, "unused_private_declaration");
}

#[test]
fn an_unused_private_declaration_can_be_exported_alone() {
    let list = fixes(PRIVATE, "helper");
    let export = titled(&list, "Export `helper` with `#scope_export`");

    assert!(!export.preferred);
    let fixed = apply(PRIVATE, export);

    // The comment stays with the declaration, and `kept` is private again after it.
    assert_eq!(
        fixed,
        "#import \"Basic\";

run :: () -> int {
    return 1;
}

#scope_export

// Not used by anything.
helper :: (n: int) -> int {
    return n * 2;
}

#scope_file

kept :: () -> int {
    return 3;
}

#scope_export

main :: () {
    print(\"%\\n\", run() + kept());
}
"
    );
    assert_fixed(&fixed, "unused_private_declaration");
}

#[test]
fn exporting_the_last_declaration_adds_no_directive_after_it() {
    let text = "#import \"Basic\";

main :: () {
    print(\"hi\\n\");
}

#scope_file

orphan :: () {}
";
    let list = fixes(text, "orphan");
    let fixed = apply(text, titled(&list, "Export `orphan` with `#scope_export`"));

    assert_eq!(
        fixed,
        "#import \"Basic\";

main :: () {
    print(\"hi\\n\");
}

#scope_export

orphan :: () {}
"
    );
    assert_fixed(&fixed, "unused_private_declaration");
}

#[test]
fn exporting_before_another_directive_adds_none_after_it() {
    let text = "#import \"Basic\";

#scope_file

orphan :: () {}

#scope_module

shared :: () {}

main :: () {
    shared();
}
";
    let list = fixes(text, "orphan");
    let fixed = apply(text, titled(&list, "Export `orphan` with `#scope_export`"));

    assert_eq!(
        fixed,
        "#import \"Basic\";

#scope_export

orphan :: () {}

#scope_module

shared :: () {}

main :: () {
    shared();
}
"
    );
    assert_fixed(&fixed, "unused_private_declaration");
}

#[test]
fn deleting_the_last_declaration_leaves_no_blank_lines_at_the_end() {
    let text = "#import \"Basic\";

main :: () {
    print(\"hi\\n\");
}

#scope_file

/* Never called. */
orphan :: () {}
";
    let list = fixes(text, "orphan");
    let fixed = apply(text, titled(&list, "Delete the unused `orphan`"));

    assert_eq!(
        fixed,
        "#import \"Basic\";

main :: () {
    print(\"hi\\n\");
}

#scope_file
"
    );
    assert_fixed(&fixed, "unused_private_declaration");
}

#[test]
fn a_variable_set_from_a_call_is_deleted_only_by_choice() {
    let text = "#import \"Basic\";

#scope_file

started := current_time_monotonic();

main :: () {
    print(\"hi\\n\");
}
";
    let list = fixes(text, "started");
    let delete = titled(&list, "Delete the unused `started`");

    assert!(!delete.preferred);
}
