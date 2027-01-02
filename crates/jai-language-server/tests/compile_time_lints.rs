//! The lifetime lints know which procedures only compile-time code runs, as the command line
//! does, although the editor's compile releases the lowered code once it is checked.
use test_support::lsp::server::{Change, Diagnostic, Doc, Server, Setup};

/// `make` returns a boxed value that points at its own frame; only `#run` calls it, and a
/// compile-time result is copied out before the frame is reused.
const RUN_ONLY: &str = "Settings :: struct { boxed: Any; }\n\
\n\
make :: () -> Settings {\n\
    s: Settings;\n\
    s.boxed = 42;\n\
    return s;\n\
}\n\
\n\
VALUE :: #run make();\n\
\n\
main :: () {\n\
}\n";

/// The same procedure, called by the program.
pub(crate) const CALLED: &str = "Settings :: struct { boxed: Any; }\n\
\n\
make :: () -> Settings {\n\
    s: Settings;\n\
    s.boxed = 42;\n\
    return s;\n\
}\n\
\n\
main :: () {\n\
    value := make();\n\
    _ = value;\n\
}\n";


/// Whether `d` is a lint rule's finding: every other diagnostic's code names what made it.
fn is_lint(d: &Diagnostic) -> bool {
    ![
        "lexer",
        "parser",
        "source",
        "limit",
        "check",
        "not-in-program",
        "config",
        "",
    ]
    .contains(&d.code.as_str())
}

/// The lint messages a server shows for `source`, a project's `main.jai`.
fn shown_lints(source: &str) -> Vec<String> {
    let mut server = Setup::stdlib().project(&[("main.jai", source)]).start();
    let main = server.open_disk("main.jai");

    server
        .diagnostics(&main)
        .into_iter()
        .filter(is_lint)
        .map(|d| d.message)
        .collect()
}

/// Each lint of `doc`: its place, its message and the places and messages of its notes.
fn shown_details(server: &mut Server, doc: &Doc) -> Vec<String> {
    server
        .diagnostics(doc)
        .into_iter()
        .filter(is_lint)
        .map(|d| {
            let related: Vec<_> = d.related.iter().map(|(at, m)| (at.range, m)).collect();

            format!("{:?} {} {related:?}", d.range, d.message)
        })
        .collect()
}

#[test]
fn a_procedure_only_a_run_calls_may_return_its_frozen_result() {
    assert_eq!(shown_lints(RUN_ONLY), Vec::<String>::new(), "{RUN_ONLY}");
}

#[test]
fn a_procedure_the_program_calls_still_reports_the_returned_address() {
    let found = shown_lints(CALLED);

    assert!(
        found.iter().any(|m| m.contains("returns the address")),
        "{CALLED}\n{found:?}"
    );
}


/// `grow` frees what `p` points at through a call; the edit in `first`, in front of both,
/// moves them. The summary of `grow` is kept (it names its code relative to its header), and
/// the lint still points into `grow`'s body where a fresh session does.
const MOVED: &str = "#import \"Basic\";\n\
\n\
first :: () {\n\
    a := 1;\n\
    _ = a;\n\
}\n\
\n\
grow :: (xs: *[..] int) {\n\
    array_add(xs, 2);\n\
}\n\
\n\
main :: () {\n\
    xs: [..] int;\n\
    array_add(*xs, 1);\n\
    p := *xs[0];\n\
    grow(*xs);\n\
    print(\"%\\n\", p.*);\n\
}\n";


#[test]
fn an_edit_before_a_procedure_keeps_the_chains_of_its_summary_in_place() {
    let mut server = Setup::stdlib().project(&[("main.jai", MOVED)]).start();
    let mut main = server.open_disk("main.jai");
    let before = shown_details(&mut server, &main);

    assert!(before.iter().any(|l| l.contains("grow")), "{before:#?}");
    server.change(
        &mut main,
        &[Change {
            marked: "a := 1;\n|_ = a;",
            new: "b := 2;\n    _ = b;\n    ",
        }],
    );

    let edited = shown_details(&mut server, &main);
    let mut fresh = Setup::stdlib()
        .project(&[("main.jai", main.text())])
        .start();
    let fresh_main = fresh.open_disk("main.jai");

    assert_eq!(
        edited,
        shown_details(&mut fresh, &fresh_main),
        "{}",
        main.text()
    );
}


/// `main` calls `release` through a variable. It returns no procedure and names no global that
/// holds one, so what every other body's indirect calls reach cannot depend on it.
pub(crate) const PASSED: &str = "#import \"Basic\";\n\
\n\
release :: (x: *int) {\n\
    free(x);\n\
}\n\
\n\
keep :: (x: *int) {\n\
}\n\
\n\
apply :: (f: (x: *int), x: *int) {\n\
    f(x);\n\
}\n\
\n\
main :: () {\n\
    p := New(int);\n\
    f := release;\n\
    f(p);\n\
    apply(keep, p);\n\
    print(\"%\\n\", p.*);\n\
}\n";


/// A body that returns a procedure decides what its callers' indirect calls reach: after an edit
/// of it, what `main` is told is what a fresh session tells.
#[test]
fn an_edit_of_a_body_that_returns_a_procedure_is_seen_by_its_callers() {
    let source = PASSED.replace("f := release;", "f := pick();")
        + "\nHandler :: #type (x: *int);\n\npick :: () -> Handler {\n    return release;\n}\n";
    let mut server = Setup::stdlib().project(&[("main.jai", &source)]).start();
    let mut main = server.open_disk("main.jai");
    let before = shown_details(&mut server, &main);

    assert!(before.iter().any(|l| l.contains("freed")), "{before:#?}");
    server.change(
        &mut main,
        &[Change {
            marked: "return |release|;",
            new: "keep",
        }],
    );

    let edited = shown_details(&mut server, &main);
    let text = source.replace("return release", "return keep");

    assert_eq!(main.text(), text);

    let mut fresh = Setup::stdlib().project(&[("main.jai", &text)]).start();
    let fresh_main = fresh.open_disk("main.jai");

    assert_eq!(edited, shown_details(&mut fresh, &fresh_main), "{text}");
}
