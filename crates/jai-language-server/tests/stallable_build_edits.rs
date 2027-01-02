//! A build file shaped like a real project's (`#run,stallable` on a procedure that creates a
//! workspace and watches its messages): an error typed into `build` is reported, and taking it
//! out brings back the program the build made.
use test_support::lsp::project;
use test_support::lsp::server::{Change, Doc, Server, Setup};

fn build(extra: &str) -> String {
    format!(
        "#import \"Basic\";\n#import \"Compiler\";\n#run,stallable build();\nbuild :: () {{\n    \
         {extra}\n    \
         w := compiler_create_workspace(\"app\");\n    options := get_build_options(w);\n    \
         options.output_type = .NO_OUTPUT;\n    set_build_options(options, w);\n    \
         compiler_begin_intercept(w);\n    add_build_file(\"src/main.jai\", w);\n    \
         while true {{\n        message := compiler_wait_for_message();\n        \
         if message.kind == .COMPLETE break;\n    }}\n    compiler_end_intercept(w);\n}}\n"
    )
}

const MAIN: &str = "#import \"Basic\";\nmain :: () {\n    left_over := 1;\n}\n";

/// Types `extra` on the blank line of `build`, or takes it out again.
fn type_in(server: &mut Server, doc: &mut Doc, extra: &str, remove: bool) {
    let marked = if remove {
        format!("{{\n    |{extra}|\n")
    } else {
        "{\n    |\n".to_owned()
    };

    server.change(
        doc,
        &[Change {
            marked: &marked,
            new: if remove {
                ""
            } else {
                extra
            },
        }],
    );
}

fn errors(server: &mut Server, doc: &Doc) -> Vec<String> {
    server
        .diagnostics(doc)
        .into_iter()
        .filter(|d| d.severity == 1)
        .map(|d| d.message)
        .collect()
}

fn check(name: &str, extra: &str, wanted: &str) {
    check_with(name, extra, wanted, true);
    check_with(name, extra, wanted, false);
}

fn check_with(name: &str, extra: &str, wanted: &str, ranged: bool) {
    let dir = project(name, &[("build.jai", &build("")), ("src/main.jai", MAIN)]);
    let mut server = Setup::stdlib().workspace_at(&dir).start();
    let mut build_doc = server.open_disk("build.jai");
    let main = server.open_disk("src/main.jai");
    let lints = |server: &mut Server| {
        server
            .diagnostics(&main)
            .iter()
            .any(|d| d.message.contains("left_over"))
    };
    let case = format!("{name} (ranged: {ranged}) with `{extra}`");

    assert_eq!(
        errors(&mut server, &build_doc),
        Vec::<String>::new(),
        "{case}"
    );
    assert!(lints(&mut server), "{case}: lints before");

    if ranged {
        type_in(&mut server, &mut build_doc, extra, false);
        assert_eq!(build_doc.text(), build(extra), "{case}");
    } else {
        server.replace(&mut build_doc, &build(extra));
    }

    let found = errors(&mut server, &build_doc);

    assert!(
        found.iter().any(|m| m.contains(wanted)),
        "{case}: {found:?}"
    );

    if ranged {
        type_in(&mut server, &mut build_doc, extra, true);
        assert_eq!(build_doc.text(), build(""), "{case}");
    } else {
        server.replace(&mut build_doc, &build(""));
    }

    assert_eq!(
        errors(&mut server, &build_doc),
        Vec::<String>::new(),
        "{case}"
    );
    assert!(lints(&mut server), "{case}: lints after");
}

#[test]
fn a_type_error_in_the_build_is_reported() {
    check("stall-type", "x: int = \"text\";", "type mismatch");
}

#[test]
fn a_report_in_the_build_is_reported() {
    check("stall-report", "compiler_report(\"too new\");", "too new");
}

#[test]
fn an_assertion_in_the_build_is_reported() {
    check("stall-assert", "assert(false, \"stop\");", "stop");
}
