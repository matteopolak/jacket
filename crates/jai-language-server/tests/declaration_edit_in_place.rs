//! Changing a top-level declaration (a procedure's header, say) replaces that declaration in the
//! kept compile and checks again only what looked its name up, instead of compiling the whole
//! program again.
use jai_language_server::{DiagnosticCode, DocumentUri, Session, Stage, TextChange};
use test_support::lsp::{open_file, project};

const MAIN: &str = "#import \"Basic\";\n\
    twice :: (a: s64) -> s64 { return a * 2; }\n\
    other :: () -> s64 { return 7; }\n\
    main :: () {\n    print(\"%\\n\", twice(21) + other());\n}\n";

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
fn a_changed_declaration_is_replaced_in_the_kept_compile() {
    let dir = project("declaration-edit", &[("main.jai", MAIN)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");

    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    // The first edit may still compile the program the file belongs to.
    let mended = MAIN.replace("a * 2", "a * 3");

    replace(&mut s, &uri, 2, &mended);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());

    let compiled = s.compile_counts().0;
    let narrowed = mended.replace("(a: s64) -> s64", "(a: s32) -> s64");

    // A header the caller still matches: the declaration is replaced and the caller checked again,
    // with no new compile.
    replace(&mut s, &uri, 3, &narrowed);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    assert_eq!(
        s.compile_counts().0,
        compiled,
        "the declaration was replaced in place"
    );

    // A header the caller does not match any more: the program is checked as a whole, and says so.
    let broken = mended.replace("(a: s64) -> s64", "(a: [] u8) -> s64");

    replace(&mut s, &uri, 4, &broken);
    assert!(
        !check_errors(&s, &uri).is_empty(),
        "main calls twice with a number"
    );

    // Back to what it was: the error goes.
    replace(&mut s, &uri, 5, &mended);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
}
