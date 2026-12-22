//! A build file shaped like a real project's (`#run,stallable` on a procedure that creates a
//! workspace and watches its messages): an error typed into `build` is reported, and taking it
//! out brings back the program the build made.
use jai_language_server::{DiagnosticSeverity, DocumentUri, Position, Range, Session, TextChange};
use test_support::lsp::{open_from_disk, project, workspace_session};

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

fn replace(s: &mut Session, uri: &DocumentUri, version: i32, text: &str) {
    let edit = TextChange {
        range: None,
        range_length: None,
        text: text.into(),
    };

    s.change(uri, version, &[edit]).unwrap();
}

/// Types `extra` on the blank line of `build`, or takes it out again.
fn type_in(s: &mut Session, uri: &DocumentUri, version: i32, extra: &str, remove: bool) {
    let at = |column: usize| Position {
        line: 4,
        character: column as u32,
    };
    let range = if remove {
        Range {
            start: at(4),
            end: at(4 + extra.len()),
        }
    } else {
        Range {
            start: at(4),
            end: at(4),
        }
    };
    let edit = TextChange {
        range: Some(range),
        range_length: None,
        text: if remove {
            String::new()
        } else {
            extra.into()
        },
    };

    s.change(uri, version, &[edit]).unwrap();
}

fn errors(s: &Session, uri: &DocumentUri) -> Vec<String> {
    s.diagnostics(uri)
        .unwrap()
        .into_iter()
        .filter(|d| d.severity == DiagnosticSeverity::Error)
        .map(|d| d.message)
        .collect()
}

fn check(name: &str, extra: &str, wanted: &str) {
    check_with(name, extra, wanted, true);
    check_with(name, extra, wanted, false);
}

fn check_with(name: &str, extra: &str, wanted: &str, ranged: bool) {
    let dir = project(name, &[("build.jai", &build("")), ("src/main.jai", MAIN)]);
    let mut s = workspace_session(&dir);
    let (build_uri, _) = open_from_disk(&mut s, &dir, "build.jai");
    let (main_uri, _) = open_from_disk(&mut s, &dir, "src/main.jai");
    let lints = |s: &Session| {
        s.diagnostics(&main_uri)
            .unwrap()
            .iter()
            .any(|d| d.message.contains("left_over"))
    };

    assert_eq!(errors(&s, &build_uri), Vec::<String>::new(), "{name}");
    assert!(lints(&s), "{name}: lints before");

    if ranged {
        type_in(&mut s, &build_uri, 2, extra, false);
    } else {
        replace(&mut s, &build_uri, 2, &build(extra));
    }

    let found = errors(&s, &build_uri);

    assert!(
        found.iter().any(|m| m.contains(wanted)),
        "{name}: {found:?}"
    );

    if ranged {
        type_in(&mut s, &build_uri, 3, extra, true);
    } else {
        replace(&mut s, &build_uri, 3, &build(""));
    }

    assert_eq!(errors(&s, &build_uri), Vec::<String>::new(), "{name}");
    assert!(lints(&s), "{name}: lints after");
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
