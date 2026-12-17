//! A file that has a compile error still shows the lints and the missing-return warnings that
//! do not depend on the code that failed.
use jai_language_server::{DiagnosticCode, DiagnosticSeverity};
use test_support::lsp::{open_file, project};

/// The `(severity, first line of the message)` of every diagnostic of `source`, in order.
fn diagnostics(name: &str, source: &str) -> Vec<(DiagnosticSeverity, String)> {
    let dir = project(name, &[("main.jai", source)]);
    let (s, uri, _) = open_file(&dir, "main.jai");

    s.diagnostics(&uri)
        .unwrap()
        .into_iter()
        .filter(|d| d.code != DiagnosticCode::rule("unreachable_statements"))
        .map(|d| (d.severity, d.message.lines().next().unwrap().to_string()))
        .collect()
}

fn has(found: &[(DiagnosticSeverity, String)], severity: DiagnosticSeverity, text: &str) -> bool {
    found
        .iter()
        .any(|(s, m)| *s == severity && m.contains(text))
}

const OWES: &str = "not all control paths return a value";

#[test]
fn another_procedure_keeps_its_lints_and_missing_return() {
    let found = diagnostics(
        "other-procedure",
        "owes :: (a: int) -> int {\n    if a > 0 { return 1; }\n}\n\nunused_here :: () {\n    left_over := 1;\n}\n\nmain :: () {\n    value: int = missing_name;\n}\n",
    );

    assert!(
        has(&found, DiagnosticSeverity::Error, "missing_name"),
        "{found:?}"
    );
    assert!(has(&found, DiagnosticSeverity::Warning, OWES), "{found:?}");
    assert!(
        has(
            &found,
            DiagnosticSeverity::Warning,
            "unused variable `left_over`"
        ),
        "{found:?}"
    );
}

#[test]
fn a_procedure_that_fails_to_check_still_warns_of_a_missing_return() {
    let found = diagnostics(
        "failing-procedure",
        "owes :: (a: int) -> int {\n    value: int = missing_name;\n    if a > 0 { return 1; }\n}\n\nmain :: () {\n}\n",
    );

    assert!(
        has(&found, DiagnosticSeverity::Error, "missing_name"),
        "{found:?}"
    );
    assert!(has(&found, DiagnosticSeverity::Warning, OWES), "{found:?}");
}

#[test]
fn a_procedure_that_fails_to_check_does_not_warn_when_every_path_returns() {
    let found = diagnostics(
        "failing-procedure-returns",
        "returns :: (a: int) -> int {\n    value: int = missing_name;\n    if a > 0 { return 1; } else { return 2; }\n}\n\nmain :: () {\n}\n",
    );

    assert!(
        has(&found, DiagnosticSeverity::Error, "missing_name"),
        "{found:?}"
    );
    assert!(!has(&found, DiagnosticSeverity::Warning, OWES), "{found:?}");
}
