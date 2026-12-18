//! Ours: a `@test` or `@bench` procedure is an entry point, so the editor never reports it or what
//! only it calls as unused code.
use jai_language_server::DiagnosticCode;
use test_support::lsp::{lean_session, uri};

/// The names the unused-code rules report in `source`.
fn unused(source: &str) -> Vec<String> {
    let mut s = lean_session();

    s.open(uri(), 1, source.into()).unwrap();
    let mut names: Vec<String> = s
        .diagnostics(&uri())
        .unwrap()
        .into_iter()
        .filter(|d| {
            d.code == DiagnosticCode::rule("unused_private_declaration")
                || d.code == DiagnosticCode::rule("unreachable_declaration")
        })
        .map(|d| d.message)
        .collect();

    names.sort();
    names
}

#[test]
fn a_private_test_and_what_only_tests_call_are_used() {
    let source = r"#scope_file
only_tests :: () {}
only_bench :: () {}
unused :: () {}
check :: () { only_tests(); } @test
speed :: () { only_bench(); } @bench
";
    let found = unused(source);

    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("`unused`"), "{found:?}");
}
