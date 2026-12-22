//! A body's use of an outer name, and the error of a macro declaring that name after it, follow
//! the body's edits.
use jai_language_server::{DiagnosticCode, DocumentUri, Session, Stage, TextChange};
use test_support::lsp::{open_file, project};

const USED: &str = "#import \"Basic\";\nK :: 7;\ndeclare :: () #expand { `K :: 5; }\n\
                    main :: () {\n    x := K;\n    declare();\n}\n";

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
fn an_edit_that_removes_the_earlier_use_removes_the_error() {
    let dir = project("outer-name-edit", &[("main.jai", USED)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");
    let unused = USED.replace("x := K;", "x := 1;");

    for version in (2..12).step_by(2) {
        let errors = check_errors(&s, &uri);

        assert!(
            errors.len() == 1 && errors[0].contains("already means the outer declaration"),
            "{version}: {errors:?}"
        );
        replace(&mut s, &uri, version, &unused);
        assert_eq!(check_errors(&s, &uri), Vec::<String>::new(), "{version}");
        replace(&mut s, &uri, version + 1, USED);
    }
}
