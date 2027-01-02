//! The lifetime lints know which procedures only compile-time code runs, as the command line
//! does, although the editor's compile releases the lowered code once it is checked.
use jai_language_server::{DiagnosticCode, Range, Stage, TextChange};
use test_support::lsp::server::{Change, Diagnostic, Doc, Server, Setup};
use test_support::lsp::{open_file, position, project};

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
const CALLED: &str = "Settings :: struct { boxed: Any; }\n\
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

fn lints(name: &str, source: &str) -> Vec<String> {
    let dir = project(name, &[("main.jai", source)]);
    let (s, uri, _) = open_file(&dir, "main.jai");

    s.diagnostics(&uri)
        .unwrap()
        .into_iter()
        .filter(|d| matches!(d.code, DiagnosticCode::Rule(_)))
        .map(|d| d.message)
        .collect()
}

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

/// The open files of one program are linted in one pass: the lifetime summaries of the program
/// are built once, not once per file.
#[test]
fn the_open_files_of_a_program_share_one_lint_pass() {
    let main = format!("#load \"other.jai\";\n{CALLED}");
    let other =
        "helper :: () -> Settings {\n    s: Settings;\n    s.boxed = 1;\n    return s;\n}\n";
    let dir = project("shared-pass", &[("main.jai", &main), ("other.jai", other)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");
    let (other_uri, _) = test_support::lsp::open_from_disk(&mut s, &dir, "other.jai");
    let before = jailint::summaries_built();
    let published = s.publications();

    assert_eq!(published.len(), 2);
    assert_eq!(jailint::summaries_built() - before, 1);
    let found: Vec<_> = s
        .diagnostics(&other_uri)
        .unwrap()
        .into_iter()
        .filter(|d| matches!(d.code, DiagnosticCode::Rule(_)))
        .map(|d| d.message)
        .collect();

    assert!(
        found.iter().any(|m| m.contains("returns the address")),
        "{found:?}"
    );
    assert!(s.diagnostics(&uri).is_ok());
}

/// The editor's own lint pass and the workspace diagnostics pass lint the same compile: its
/// lifetime summaries are built once for both.
#[test]
fn the_workspace_pass_reuses_the_summaries_the_editor_lint_built() {
    let dir = project("shared-summaries", &[("main.jai", CALLED)]);
    let (s, uri, _) = open_file(&dir, "main.jai");
    let before = jailint::summaries_built();

    s.enable_workspace_diagnostics();
    assert!(s.diagnostics(&uri).is_ok());
    assert!(s.indexing_pending(), "the workspace pass is waiting");

    while s.indexing_pending() {
        s.index_workspace();
    }

    assert_eq!(jailint::summaries_built() - before, 1);
}

/// After an edit inside `main`'s body, the next lint pass reuses what the last one found in
/// `make`, which the edit cannot have changed, and reports what a fresh session does.
#[test]
fn a_body_edit_reuses_the_lints_of_the_other_procedures() {
    let dir = project("reused-lints", &[("main.jai", CALLED)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");
    let lints = |s: &jai_language_server::Session| -> Vec<String> {
        s.diagnostics(&uri)
            .unwrap()
            .into_iter()
            .filter(|d| matches!(d.code, DiagnosticCode::Rule(_)))
            .map(|d| d.message)
            .collect()
    };

    assert!(lints(&s).iter().any(|m| m.contains("returns the address")));
    let at = CALLED.find("_ = value;").unwrap();
    let inserted = "other := 2;\n_ = other;\n";

    s.change(
        &uri,
        2,
        &[TextChange {
            range: Some(Range {
                start: position(CALLED, at),
                end: position(CALLED, at),
            }),
            range_length: None,
            text: inserted.into(),
        }],
    )
    .unwrap();
    let before = jailint::statements_reused();
    let edited = lints(&s);
    let text = format!("{}{inserted}{}", &CALLED[..at], &CALLED[at..]);

    assert!(jailint::statements_reused() > before);
    assert_eq!(edited, self::lints("reused-lints-fresh", &text));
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

fn lint_details(
    s: &jai_language_server::Session,
    uri: &jai_language_server::DocumentUri,
) -> Vec<String> {
    s.diagnostics(uri)
        .unwrap()
        .into_iter()
        .filter(|d| matches!(d.code, DiagnosticCode::Rule(_)))
        .map(|d| {
            let related: Vec<_> = d.related.iter().map(|r| (r.range, &r.message)).collect();

            format!("{:?} {} {related:?}", d.range, d.message)
        })
        .collect()
}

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

/// The editor's own route after an edit: the quick pass publishes what it can at once, and the
/// full pass follows. The quick one leaves what the last full pass kept, so the full one still
/// reuses it, after every edit.
#[test]
fn the_quick_pass_leaves_what_the_full_pass_reuses() {
    let dir = project("quick-pass-reuse", &[("main.jai", CALLED)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");

    assert!(s.diagnostics(&uri).is_ok());
    let at = position(CALLED, CALLED.find("_ = value;").unwrap());

    for version in 2..5 {
        s.change(
            &uri,
            version,
            &[TextChange {
                range: Some(Range {
                    start: at,
                    end: at,
                }),
                range_length: None,
                text: format!("v{version} := 2;\n_ = v{version};\n"),
            }],
        )
        .unwrap();
        let quick = s.publications_staged(Stage::Compile);

        assert!(
            quick[0]
                .2
                .iter()
                .any(|d| d.message.contains("returns the address")),
            "{quick:#?}"
        );
        let before = jailint::statements_reused();

        assert!(s.diagnostics(&uri).is_ok());
        assert!(
            jailint::statements_reused() > before,
            "the full pass after edit {version} reused nothing"
        );
    }
}

/// `main` calls `release` through a variable. It returns no procedure and names no global that
/// holds one, so what every other body's indirect calls reach cannot depend on it.
const PASSED: &str = "#import \"Basic\";\n\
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

/// An edit of a body that handles procedures, without returning or storing one, keeps the
/// program's table of what indirect calls reach, and finds what a fresh session does.
#[test]
fn an_edit_of_a_body_that_calls_through_a_variable_keeps_the_call_targets() {
    let dir = project("kept-targets", &[("main.jai", PASSED)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");
    let before = lint_details(&s, &uri);

    assert!(before.iter().any(|l| l.contains("freed")), "{before:#?}");
    let built = jailint::call_targets_built();
    let mut text = PASSED.to_string();
    let mut found = Vec::new();

    for (version, (was, now)) in [("= release", "= keep"), ("= keep", "= release")]
        .into_iter()
        .enumerate()
    {
        let at = text.find(was).unwrap();

        s.change(
            &uri,
            version as i32 + 2,
            &[TextChange {
                range: Some(Range {
                    start: position(&text, at),
                    end: position(&text, at + was.len()),
                }),
                range_length: None,
                text: now.into(),
            }],
        )
        .unwrap();
        text = text.replacen(was, now, 1);
        found.push((text.clone(), lint_details(&s, &uri)));
        assert_eq!(jailint::call_targets_built(), built, "after {now}");
    }

    for (text, edited) in found {
        let fresh = project("kept-targets-fresh", &[("main.jai", &text)]);
        let (fresh, fresh_uri, _) = open_file(&fresh, "main.jai");

        assert_eq!(edited, lint_details(&fresh, &fresh_uri), "{text}");
    }
}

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
