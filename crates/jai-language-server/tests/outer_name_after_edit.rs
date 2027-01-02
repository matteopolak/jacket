//! A body's use of an outer name, and the error of a macro declaring that name after it, follow
//! the body's edits.
use test_support::lsp::project;
use test_support::lsp::server::{Doc, Server, Setup};

/// `DiagnosticSeverity.Hint` on the wire.
const HINT: u8 = 4;

const USED: &str = "#import \"Basic\";\nK :: 7;\ndeclare :: () #expand { `K :: 5; }\n\
                    main :: () {\n    x := K;\n    declare();\n}\n";

/// The messages of the check's errors, without the hints that point at the places they name.
fn check_errors(server: &mut Server, doc: &Doc) -> Vec<String> {
    server
        .diagnostics(doc)
        .into_iter()
        .filter(|d| d.code == "check" && d.severity != HINT)
        .map(|d| d.message)
        .collect()
}

#[test]
fn an_edit_that_removes_the_earlier_use_removes_the_error() {
    let dir = project("outer-name-edit", &[("main.jai", USED)]);
    let mut server = Setup::stdlib().workspace_at(dir.path()).start();
    let mut doc = server.open_disk("main.jai");
    let unused = USED.replace("x := K;", "x := 1;");

    for round in 0..5 {
        let errors = check_errors(&mut server, &doc);

        assert!(
            errors.len() == 1 && errors[0].contains("already means the outer declaration"),
            "{round}: {errors:?}"
        );
        server.replace(&mut doc, &unused);
        assert_eq!(
            check_errors(&mut server, &doc),
            Vec::<String>::new(),
            "{round}"
        );
        server.replace(&mut doc, USED);
    }
}
