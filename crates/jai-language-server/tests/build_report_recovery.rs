//! After a build program reports an error and the build file is put right, the server answers
//! exactly as a fresh one does: diagnostics, lints and semantic tokens, for open files and for
//! files opened later.
use jai_language_server::{Diagnostic, DiagnosticSeverity, DocumentUri, Session, TextChange};
use test_support::lsp::{open_from_disk, project, uri_of, workspace_session};

fn build(max: u32, report: &str) -> String {
    format!(
        "#import \"Basic\";\n#import \"Compiler\";\n#run build();\nbuild :: () {{\n    \
         {report}\n    \
         set_build_options_dc(.{{do_output = false}});\n    w := compiler_create_workspace(\"app\");\n    \
         options := get_build_options(w);\n    options.output_type = .NO_OUTPUT;\n    \
         set_build_options(options, w);\n    add_build_file(\"src/main.jai\", w);\n}}\n\
         VERSION :: {max};\n"
    )
}

const CHECK: &str = "if VERSION > 2 compiler_report(\"too new\");";

const MAIN: &str = "#import \"Basic\";\n#load \"other.jai\";\nhelper :: (x: int) -> int { return x * 2; }\n\
    main :: () {\n    left_over := 1;\n    answer := helper(21);\n    print(\"%\\n\", answer);\n}\n";

const OTHER: &str =
    "#import \"Basic\";\nother :: () -> int {\n    unused := 2;\n    return 3;\n}\n";

fn shown(s: &Session, uri: &DocumentUri) -> Vec<(DiagnosticSeverity, String)> {
    s.diagnostics(uri)
        .unwrap()
        .into_iter()
        .map(|d: Diagnostic| (d.severity, d.message))
        .collect()
}

fn tokens(s: &Session, uri: &DocumentUri) -> usize {
    s.semantic_tokens(uri).unwrap().len()
}

fn replace(s: &mut Session, uri: &DocumentUri, version: i32, text: &str) {
    let edit = TextChange {
        range: None,
        range_length: None,
        text: text.into(),
    };

    s.change(uri, version, &[edit]).unwrap();
}

fn recovers(name: &str, broken: &str) {
    let good = build(1, CHECK);
    let dir = project(
        name,
        &[
            ("build.jai", &good),
            ("src/main.jai", MAIN),
            ("src/other.jai", OTHER),
        ],
    );
    let mut s = workspace_session(&dir);
    let (build_uri, _) = open_from_disk(&mut s, &dir, "build.jai");
    let (main_uri, _) = open_from_disk(&mut s, &dir, "src/main.jai");
    let before = (shown(&s, &main_uri), tokens(&s, &main_uri));

    assert!(
        before.0.iter().any(|(_, m)| m.contains("left_over")),
        "{before:?}"
    );
    assert!(before.1 > 0);
    replace(&mut s, &build_uri, 2, broken);
    let _ = shown(&s, &build_uri);

    replace(&mut s, &build_uri, 3, &good);

    assert_eq!(shown(&s, &main_uri), before.0, "{name}: diagnostics");
    assert_eq!(tokens(&s, &main_uri), before.1, "{name}: tokens");

    let other_uri = uri_of(&dir.join("src/other.jai"));

    s.open(other_uri.clone(), 1, OTHER.into()).unwrap();

    let mut fresh = workspace_session(&dir);

    fresh.open(other_uri.clone(), 1, OTHER.into()).unwrap();
    assert_eq!(shown(&s, &other_uri), shown(&fresh, &other_uri), "{name}");
    assert!(
        shown(&s, &other_uri)
            .iter()
            .any(|(_, m)| m.contains("unused"))
    );
    assert_eq!(tokens(&s, &other_uri), tokens(&fresh, &other_uri), "{name}");
    assert!(tokens(&s, &other_uri) > 0);
}

#[test]
fn a_reported_error_in_the_build_program_does_not_outlast_the_edit_back() {
    recovers("report", &build(3, CHECK));
}

#[test]
fn a_syntax_error_in_the_build_file_does_not_outlast_the_edit_back() {
    recovers("syntax", &build(1, "x := ;"));
}

#[test]
fn an_assertion_in_the_build_program_does_not_outlast_the_edit_back() {
    recovers("assert", &build(1, "assert(false, \"stop\");"));
}

#[test]
fn a_report_typed_into_the_build_body_does_not_outlast_the_edit_back() {
    recovers("report-body", &build(1, "compiler_report(\"too new\");"));
}
