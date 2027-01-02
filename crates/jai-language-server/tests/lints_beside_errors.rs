//! A file that has a compile error still shows the lints and the missing-return warnings that
//! do not depend on the code that failed.
use test_support::lsp::server::{Diagnostic, Setup};

const ERROR: u8 = 1;
const WARNING: u8 = 2;

/// What is published for `source` as the only file of a project.
fn published(source: &str) -> Vec<Diagnostic> {
    let mut server = Setup::stdlib().project(&[("main.jai", source)]).start();
    let main = server.open_disk("main.jai");

    server
        .diagnostics(&main)
        .into_iter()
        // Not the hints published at the places a note points to.
        .filter(|d| d.severity != 4)
        .collect()
}

/// The `(severity, first line of the message)` of every diagnostic of `source`, in order.
fn diagnostics(source: &str) -> Vec<(u8, String)> {
    published(source)
        .into_iter()
        .filter(|d| d.code != "unreachable_statements")
        .map(|d| (d.severity, d.message.lines().next().unwrap().to_string()))
        .collect()
}

fn has(found: &[(u8, String)], severity: u8, text: &str) -> bool {
    found
        .iter()
        .any(|(s, m)| *s == severity && m.contains(text))
}

const OWES: &str = "not all control paths return a value";

#[test]
fn another_procedure_keeps_its_lints_and_missing_return() {
    let found = diagnostics(
        "owes :: (a: int) -> int {\n    if a > 0 { return 1; }\n}\n\nunused_here :: () {\n    left_over := 1;\n}\n\nmain :: () {\n    value: int = missing_name;\n}\n",
    );

    assert!(has(&found, ERROR, "missing_name"), "{found:?}");
    assert!(has(&found, WARNING, OWES), "{found:?}");
    assert!(
        has(&found, WARNING, "unused variable `left_over`"),
        "{found:?}"
    );
}

#[test]
fn a_procedure_that_fails_to_check_still_warns_of_a_missing_return() {
    let found = diagnostics(
        "owes :: (a: int) -> int {\n    value: int = missing_name;\n    if a > 0 { return 1; }\n}\n\nmain :: () {\n}\n",
    );

    assert!(has(&found, ERROR, "missing_name"), "{found:?}");
    assert!(has(&found, WARNING, OWES), "{found:?}");
}

#[test]
fn a_procedure_that_fails_to_check_does_not_warn_when_every_path_returns() {
    let found = diagnostics(
        "returns :: (a: int) -> int {\n    value: int = missing_name;\n    if a > 0 { return 1; } else { return 2; }\n}\n\nmain :: () {\n}\n",
    );

    assert!(has(&found, ERROR, "missing_name"), "{found:?}");
    assert!(!has(&found, WARNING, OWES), "{found:?}");
}

#[test]
fn rules_that_read_what_a_call_does_run_on_the_statements_before_a_failure() {
    // `min_max`, `push_in_static_if` and `defer_in_loop` read what the callee does; the cases
    // after the failure were never checked.
    let source = "#import \"Basic\";\n\
        broken :: (n: int) {\n\
        \x20   a := min(0, max(100, n));\n\
        \x20   #if true {\n\
        \x20       push_allocator(context.allocator);\n\
        \x20   }\n\
        \x20   buffer := alloc(64);\n\
        \x20   for 0..n {\n\
        \x20       defer free(buffer);\n\
        \x20       print(\"%\\n\", it);\n\
        \x20   }\n\
        \x20   nothing_called_this(n);\n\
        \x20   b := min(0, max(100, n));\n\
        \x20   #if true {\n\
        \x20       push_allocator(context.allocator);\n\
        \x20   }\n\
        \x20   other := alloc(64);\n\
        \x20   for 0..n {\n\
        \x20       defer free(other);\n\
        \x20       print(\"%\\n\", it);\n\
        \x20   }\n\
        }\n\
        main :: () { broken(1); }\n";
    let found = published(source);
    let failure = source.find("nothing_called_this").unwrap();
    let failure_line = source[..failure].matches('\n').count() as u32;

    for rule in ["min_max", "push_in_static_if", "defer_in_loop"] {
        let lines: Vec<u32> = found
            .iter()
            .filter(|d| d.code == rule)
            .map(|d| d.range.start.line)
            .collect();

        assert_eq!(lines.len(), 1, "{rule}: {lines:?} in {found:?}\n{source}");
        assert!(lines[0] < failure_line, "{rule}: {lines:?}");
    }
}
