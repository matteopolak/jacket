//! Typing in a body of a program a metaprogram built replaces that body in the kept compile
//! instead of compiling the whole program again.
use jai_language_server::{DiagnosticCode, DocumentUri, Session, Stage, TextChange};
use test_support::lsp::{open_file, project};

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
