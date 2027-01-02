//! A body edit in a program a metaprogram built compiles nothing.

use jai_language_server::{DiagnosticCode, DocumentUri, Session, Stage, TextChange};
use test_support::lsp::{open_file, project};

use crate::body_edit_in_built_program::BUILT_UTIL;

const FIRST: &str = "#import \"Basic\";\n#import \"Compiler\";\n#run build();\nbuild :: () {\n    \
    set_build_options_dc(.{do_output = false});\n    w := compiler_create_workspace(\"app\");\n    \
    options := get_build_options(w);\n    options.output_type = .NO_OUTPUT;\n    \
    set_build_options(options, w);\n    add_build_file(\"main.jai\", w);\n}\n";

const MAIN: &str = "#import \"Basic\";\nmain :: () {\n    answer := 41 + 1;\n    \
                    print(\"%\\n\", answer);\n}\n";

fn replace(s: &mut Session, uri: &DocumentUri, version: i32, text: &str) {
    s.change(
        uri,
        version,
        &[TextChange {
            range: None,
            range_length: None,
            text: text.into(),
        }],
    )
    .unwrap();
}

fn check_errors(s: &Session, uri: &DocumentUri) -> Vec<String> {
    s.diagnostics_at(uri, Stage::Compile)
        .unwrap()
        .into_iter()
        .filter(|d| d.code == DiagnosticCode::Check)
        .map(|d| d.message)
        .collect()
}

#[test]
fn an_edit_in_a_body_of_a_built_program_compiles_nothing() {
    let dir = project(
        "body-edit-built",
        &[("first.jai", FIRST), ("main.jai", MAIN)],
    );
    let (mut s, uri, _) = open_file(&dir, "main.jai");

    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    // The first compile only finds which program builds the file; the next is the program.
    replace(&mut s, &uri, 2, &MAIN.replace("41", "40"));
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    let compiled = s.compile_counts().0;

    for version in 3..6 {
        let text = MAIN.replace("41", &(40 + version).to_string());

        replace(&mut s, &uri, version, &text);
        assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
        assert_eq!(s.compile_counts().0, compiled, "edit {version}");
    }

    replace(&mut s, &uri, 7, &MAIN.replace("41 + 1", "missing + 1"));
    assert!(!check_errors(&s, &uri).is_empty());
    assert_eq!(s.compile_counts().0, compiled);

    replace(&mut s, &uri, 8, MAIN);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    assert_eq!(s.compile_counts().0, compiled);
}

const BUILT_FIRST: &str = "#import \"Compiler\";\n#run build();\nbuild :: () {\n    \
    w := compiler_create_workspace(\"app\");\n    add_build_file(\"src/main.jai\", w);\n    \
    add_build_string(\"LIMIT :: 3;\", w);\n}\n";

const BUILT_MAIN: &str = "#load \"util.jai\";\nmain :: () { x := clamp_it(9); }\n";

/// A file that only the program a metaprogram built has (the answering compile is the
/// metaprogram's own) is edited in place too.
#[test]
fn an_edit_in_a_body_of_a_file_only_the_built_program_has_compiles_nothing() {
    let dir = project(
        "body-edit-built-file",
        &[
            ("first.jai", BUILT_FIRST),
            ("src/main.jai", BUILT_MAIN),
            ("src/util.jai", BUILT_UTIL),
        ],
    );
    let (mut s, uri, _) = open_file(&dir, "src/util.jai");

    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    replace(
        &mut s,
        &uri,
        2,
        &BUILT_UTIL.replace("return x;", "return x + 0;"),
    );
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    let compiled = s.compile_counts().0;

    for version in 3..6 {
        let text = BUILT_UTIL.replace("return x;", &format!("return x + {version};"));

        replace(&mut s, &uri, version, &text);
        assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
        assert_eq!(s.compile_counts().0, compiled, "edit {version}");
    }

    replace(
        &mut s,
        &uri,
        7,
        &BUILT_UTIL.replace("return x;", "return missing;"),
    );
    assert!(!check_errors(&s, &uri).is_empty());
    assert_eq!(s.compile_counts().0, compiled);

    replace(&mut s, &uri, 8, BUILT_UTIL);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    assert_eq!(s.compile_counts().0, compiled);
}

/// What the edit cost, not only whether a program was compiled: the full diagnostics (which
/// compile when they must) and the bodies replaced in the kept compile. A server that answered
/// the file from a compile of its own, or compiled again, would not count a replacement.
#[test]
fn each_edit_in_a_body_of_a_file_only_the_built_program_has_is_a_replacement() {
    // The metaprogram is the project's entry, so the program that answers for a file of the
    // program it builds is the metaprogram's own compile, which holds the built one beside it.
    let dir = project(
        "body-edit-built-file-counted",
        &[
            ("jacket.toml", "[project]\nentry = [\"first.jai\"]\n"),
            ("first.jai", BUILT_FIRST),
            ("src/main.jai", BUILT_MAIN),
            ("src/util.jai", BUILT_UTIL),
        ],
    );
    let (mut s, uri, _) = open_file(&dir, "src/util.jai");
    let errors = |s: &Session| -> Vec<String> {
        s.diagnostics(&uri)
            .unwrap()
            .into_iter()
            .filter(|d| d.code == DiagnosticCode::Check)
            .map(|d| d.message)
            .collect()
    };

    assert_eq!(errors(&s), Vec::<String>::new());
    replace(
        &mut s,
        &uri,
        2,
        &BUILT_UTIL.replace("return x;", "return x + 0;"),
    );
    assert_eq!(errors(&s), Vec::<String>::new());
    let (compiled, replaced) = (s.compile_counts().0, s.compile_work().bodies);

    for (n, version) in (3..6).enumerate() {
        let text = BUILT_UTIL.replace("return x;", &format!("return x + {version};"));

        replace(&mut s, &uri, version, &text);
        assert_eq!(errors(&s), Vec::<String>::new());
        assert_eq!(s.compile_counts().0, compiled, "edit {version} compiled");
        assert_eq!(
            s.compile_work().bodies,
            replaced + n + 1,
            "edit {version} replaced no body"
        );
    }

    replace(
        &mut s,
        &uri,
        7,
        &BUILT_UTIL.replace("return x;", "return missing;"),
    );
    assert!(!errors(&s).is_empty());
    assert_eq!(s.compile_counts().0, compiled);
}
