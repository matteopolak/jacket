//! Errors of a `Scope` lookup in a macro body, raised by the expansions at its call sites.
use jai_language_server::Range;
use test_support::lsp::server::{Change, Diagnostic, Setup};

const MACRO: &str = "#import \"Basic\";\nreport :: (caller := #scope_caller) #expand {\n    print(\"depth % in %\\n\", caller.depth, caller.hey);\n}\n";
const FIRST: &str = "first_level :: () {\n    depth := 1;\n    report();\n}\n";
const SECOND: &str = "second_level :: () {\n    depth := 2;\n    hey := 6;\n    report();\n}\n";
const MAIN: &str = "main :: () { first_level(); second_level(); }\n";

fn text() -> String {
    format!("{MACRO}{FIRST}{SECOND}{MAIN}")
}

fn summary(diagnostics: &[Diagnostic]) -> Vec<(Range, u8, String)> {
    let mut all: Vec<_> = diagnostics
        .iter()
        .map(|d| (d.range, d.severity, d.message.clone()))
        .collect();

    all.sort_by_key(|(r, s, m)| (r.start.line, r.start.character, *s, m.clone()));
    all
}

#[test]
fn removing_the_call_that_raised_an_error_removes_it() {
    let (mut server, mut main) = Setup::stdlib().open(&text());
    let before = server.diagnostics(&main);

    assert!(
        before
            .iter()
            .any(|d| d.message.contains("`hey` is not declared")),
        "{}\n{before:?}",
        text()
    );

    server.change(
        &mut main,
        &[Change {
            marked: "    |report();\n}\nsecond_level",
            new: "// ",
        }],
    );
    let edited = server.diagnostics(&main);
    let (mut fresh, doc) = Setup::stdlib().open(main.text());

    assert_eq!(
        summary(&edited),
        summary(&fresh.diagnostics(&doc)),
        "{}",
        main.text()
    );
}

#[test]
fn one_problem_is_one_diagnostic_at_the_use() {
    let (mut server, main) = Setup::stdlib().open(&text());
    let found: Vec<Diagnostic> = server
        .diagnostics(&main)
        .into_iter()
        // Not the hints published at the places a note points to.
        .filter(|d| d.severity != 4)
        .collect();

    let errors: Vec<_> = found
        .iter()
        .filter(|d| d.message.contains("`hey` is not declared"))
        .collect();

    assert_eq!(errors.len(), 1, "{found:?}");
    let at = errors[0].range;

    // At the call that expands the macro, with the place in the body as its note.
    assert_eq!(at.start.line, 6, "{found:?}");
    assert_eq!(errors[0].related[0].0.range.start.line, 2, "{found:?}");

    assert_eq!(
        found.iter().filter(|d| d.range == at).count(),
        1,
        "{found:?}"
    );
}
