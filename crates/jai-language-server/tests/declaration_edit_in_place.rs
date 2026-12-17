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

#[test]
fn declarations_pasted_between_declarations_are_added_to_the_kept_compile() {
    let dir = project("declaration-paste", &[("main.jai", MAIN)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");

    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());

    // The first edit may still compile the program the file belongs to.
    let mended = MAIN.replace("a * 2", "a * 3");

    replace(&mut s, &uri, 2, &mended);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());

    let compiled = s.compile_counts().0;
    let line = "twice :: (a: s64) -> s64 { return a * 3; }\n";
    let pasted = mended.replace(
        line,
        &format!(
            "{line}thrice :: (a: s64) -> s64 {{ return a * 3; }}\n\
             quad :: (a: s64) -> s64 {{ return twice(twice(a)); }}\n"
        ),
    );

    replace(&mut s, &uri, 3, &pasted);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    assert_eq!(
        s.compile_counts().0,
        compiled,
        "the pasted declarations were added in place"
    );

    // The new names are in the compile: a body that calls one is checked against it.
    let used = pasted.replace("twice(21)", "quad(21)");

    replace(&mut s, &uri, 4, &used);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    assert_eq!(s.compile_counts().0, compiled);

    // A pasted declaration with an error is reported, and the error goes with the declaration.
    let wrong = used.replace(
        "quad :: ",
        "wrong :: () -> s64 { return \"text\"; }\nquad :: ",
    );

    replace(&mut s, &uri, 5, &wrong);
    assert!(!check_errors(&s, &uri).is_empty(), "the pasted error");
    // Taking a declaration away is a check of the whole program: what only it reached would
    // stay checked in the kept compile, and a fresh compile would not have it.
    replace(&mut s, &uri, 6, &used);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    assert_eq!(s.compile_counts().0, compiled + 1);
}

#[test]
fn an_edit_across_several_declarations_replaces_them_in_the_kept_compile() {
    let dir = project("declaration-across", &[("main.jai", MAIN)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");

    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());

    let mended = MAIN.replace("a * 2", "a * 3");

    replace(&mut s, &uri, 2, &mended);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());

    let compiled = s.compile_counts().0;
    // Two declarations renamed and the call that uses them, in one change.
    let renamed = mended.replace("twice", "double").replace("other", "seven");

    replace(&mut s, &uri, 3, &renamed);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    assert_eq!(
        s.compile_counts().0,
        compiled,
        "the declarations were replaced in place"
    );

    // Two declarations deleted with the call to them: no name is left to look up.
    let removed = "#import \"Basic\";\nmain :: () {\n    print(\"%\\n\", 1);\n}\n";

    replace(&mut s, &uri, 4, removed);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    assert_eq!(s.compile_counts().0, compiled);
}

const SHAPES: &str = "#import \"Basic\";\n\
    Point :: struct { x: s64; y: s64; }\n\
    Kind :: enum { A; B; }\n\
    sum :: (p: Point) -> s64 { return p.x + p.y; }\n\
    main :: () {\n    p: Point;\n    print(\"%\\n\", sum(p));\n}\n";

#[test]
fn a_changed_struct_or_enum_is_replaced_and_what_used_it_is_checked_again() {
    let dir = project("declaration-type-edit", &[("main.jai", SHAPES)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");

    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    // The first edit may still compile the program the file belongs to.
    let first = SHAPES.replace("x: s64; y: s64;", "x: s64; y: s64; z: s64;");

    replace(&mut s, &uri, 2, &first);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());

    let compiled = s.compile_counts().0;
    let gained = first.replace("z: s64;", "z: s64; w: s64;");

    replace(&mut s, &uri, 3, &gained);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    assert_eq!(
        s.compile_counts().0,
        compiled,
        "the struct was replaced in place"
    );

    // A member the user reads goes: the body that reads it says so.
    let lost = gained.replace("x: s64; y: s64;", "y: s64;");

    replace(&mut s, &uri, 4, &lost);
    assert!(
        !check_errors(&s, &uri).is_empty(),
        "sum reads the member that went"
    );
    replace(&mut s, &uri, 5, &gained);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());

    let enum_edit = gained.replace("A; B;", "A; B; C;");

    replace(&mut s, &uri, 6, &enum_edit);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
}
