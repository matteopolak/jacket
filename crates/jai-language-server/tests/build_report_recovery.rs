//! After a build program reports an error and the build file is put right, the server answers
//! exactly as a fresh one does: diagnostics, lints and semantic tokens, for open files and for
//! files opened later.
use test_support::lsp::project;
use test_support::lsp::server::{Doc, Server, Setup};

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

/// Each published diagnostic's severity, as on the wire, and message.
pub(crate) fn published(server: &mut Server, doc: &Doc) -> Vec<(u8, String)> {
    server
        .diagnostics(doc)
        .into_iter()
        .map(|d| (d.severity, d.message))
        .collect()
}

fn token_count(server: &mut Server, doc: &Doc) -> usize {
    server.semantic_tokens(doc).len()
}

pub(crate) fn mentions(server: &mut Server, doc: &Doc, name: &str) -> bool {
    published(server, doc).iter().any(|(_, m)| m.contains(name))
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
    let start = || Setup::stdlib().workspace_at(dir.path()).start();
    let mut s = start();
    let mut build_doc = s.open_disk("build.jai");
    let main = s.open_disk("src/main.jai");
    let before = (published(&mut s, &main), token_count(&mut s, &main));

    assert!(
        before.0.iter().any(|(_, m)| m.contains("left_over")),
        "{before:?}"
    );
    assert!(before.1 > 0);
    s.replace(&mut build_doc, broken);
    let _ = published(&mut s, &build_doc);

    s.replace(&mut build_doc, &good);

    assert_eq!(published(&mut s, &main), before.0, "{name}: diagnostics");
    assert_eq!(token_count(&mut s, &main), before.1, "{name}: tokens");

    let other = s.open("src/other.jai", OTHER);
    let mut fresh = start();
    let fresh_other = fresh.open("src/other.jai", OTHER);
    let found = published(&mut s, &other);

    assert_eq!(found, published(&mut fresh, &fresh_other), "{name}");
    assert!(found.iter().any(|(_, m)| m.contains("unused")));
    assert_eq!(
        token_count(&mut s, &other),
        token_count(&mut fresh, &fresh_other),
        "{name}"
    );
    assert!(token_count(&mut s, &other) > 0);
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

pub(crate) fn naming(file: &str) -> String {
    format!(
        "#import \"Basic\";\n#import \"Compiler\";\n#run build();\nbuild :: () {{\n    \
         set_build_options_dc(.{{do_output = false}});\n    w := compiler_create_workspace(\"app\");\n    \
         options := get_build_options(w);\n    options.output_type = .NO_OUTPUT;\n    \
         set_build_options(options, w);\n    add_build_file(\"{file}\", w);\n}}\n"
    )
}

#[test]
fn a_body_that_names_the_built_file_is_run_again_when_edited() {
    let first = naming("src/a.jai");
    let dir = project(
        "names-file",
        &[
            ("build.jai", &first),
            (
                "src/a.jai",
                "#import \"Basic\";\nmain :: () {\n    only_in_a := 1;\n}\n",
            ),
            (
                "src/b.jai",
                "#import \"Basic\";\nmain :: () {\n    only_in_b := 2;\n}\n",
            ),
        ],
    );
    let mut s = Setup::stdlib().workspace_at(dir.path()).start();
    let mut build_doc = s.open_disk("build.jai");
    let a = s.open_disk("src/a.jai");
    let b = s.open_disk("src/b.jai");

    assert!(mentions(&mut s, &a, "only_in_a"));
    assert!(!mentions(&mut s, &b, "only_in_b"));
    s.replace(&mut build_doc, &naming("src/b.jai"));
    assert!(mentions(&mut s, &b, "only_in_b"));
    assert!(!mentions(&mut s, &a, "only_in_a"));
}

fn through_a_constant(file: &str) -> String {
    naming("FILE").replace("\"FILE\"", "FILE") + &format!("FILE :: \"{file}\";\n")
}


fn builds_what_it_names(name: &str, text: &dyn Fn(&str) -> String) {
    let dir = project(
        name,
        &[
            ("build.jai", &text("src/a.jai")),
            (
                "src/a.jai",
                "#import \"Basic\";\nmain :: () {\n    only_in_a := 1;\n}\n",
            ),
            (
                "src/b.jai",
                "#import \"Basic\";\nmain :: () {\n    only_in_b := 2;\n}\n",
            ),
        ],
    );
    let mut s = Setup::stdlib().workspace_at(dir.path()).start();
    let mut build_doc = s.open_disk("build.jai");
    let a = s.open_disk("src/a.jai");
    let b = s.open_disk("src/b.jai");

    assert!(mentions(&mut s, &a, "only_in_a"));
    s.replace(&mut build_doc, &text("src/b.jai"));
    assert!(mentions(&mut s, &b, "only_in_b"), "{name}");
    assert!(!mentions(&mut s, &a, "only_in_a"), "{name}");
}

#[test]
fn a_constant_the_build_reads_is_run_again_when_edited() {
    builds_what_it_names("names-constant", &through_a_constant);
}

pub(crate) fn through_a_helper(file: &str) -> String {
    naming("x").replace("\"x\"", "chosen()")
        + &format!("chosen :: () -> string {{\n    return \"{file}\";\n}}\n")
}

#[test]
fn a_procedure_the_build_calls_is_run_again_when_edited() {
    builds_what_it_names("names-helper", &through_a_helper);
}
