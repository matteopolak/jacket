//! A call whose argument and parameter types print the same (two copies of one module, say) says
//! where each type is declared.
//!
//! Ours: how jaic words, codes and hints its diagnostics
use jaic::diagnostics::Diagnostic;
use test_support::compiler::{compile_virtual, compile_virtual_rendered};

fn error_of(files: &[(&str, &str)]) -> Diagnostic {
    match compile_virtual(files, "/main.jai", |_| {}).1 {
        Err(d) => *d,
        Ok(()) => panic!("expected an error"),
    }
}

/// The error of `files` as printed, notes and their locations included.
fn printed(files: &[(&str, &str)]) -> String {
    compile_virtual_rendered(files, "/main.jai", |_| {}).expect_err("expected an error")
}

/// The text of every note of `d`.
fn notes(d: &Diagnostic) -> String {
    d.notes
        .iter()
        .map(|(_, text)| text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn two_types_with_one_name_are_told_apart_by_where_they_are_declared() {
    let d = error_of(&[
        (
            "/main.jai",
            "A :: #import,file \"/one/module.jai\";\nB :: #import,file \"/two/module.jai\";\nmain :: () {\n    v := A.make();\n    B.take(v);\n}\n",
        ),
        (
            "/one/module.jai",
            "Vec2 :: struct { x: s64; }\nmake :: () -> Vec2 { v: Vec2; return v; }\n",
        ),
        (
            "/two/module.jai",
            "Vec2 :: struct { x: s64; }\ntake :: (v: Vec2) {}\n",
        ),
    ]);

    assert!(
        d.message
            .contains("argument of type `Vec2` does not match parameter type `Vec2`"),
        "{}",
        d.message
    );
    let notes = notes(&d);

    assert!(
        notes.contains("the argument's `Vec2` is declared here")
            && notes.contains("the parameter's `Vec2` is declared here"),
        "{notes}"
    );
}

/// The notes point at each declaration, so they print its file and line like any location.
#[test]
fn each_declaration_is_shown_at_its_file_and_line() {
    let rendered = printed(&[
        (
            "/main.jai",
            "A :: #import,file \"/one/module.jai\";\nB :: #import,file \"/two/module.jai\";\nmain :: () {\n    v := A.make();\n    B.take(v);\n}\n",
        ),
        (
            "/one/module.jai",
            "Vec2 :: struct { x: s64; }\nmake :: () -> Vec2 { v: Vec2; return v; }\n",
        ),
        (
            "/two/module.jai",
            "\nVec2 :: struct { x: s64; }\ntake :: (v: Vec2) {}\n",
        ),
    ]);

    assert!(
        rendered.contains("one/module.jai:1:") && rendered.contains("two/module.jai:2:"),
        "{rendered}"
    );
}

#[test]
fn a_pointer_to_each_is_told_apart_the_same_way() {
    let printed = printed(&[
        (
            "/main.jai",
            "A :: #import,file \"/one/module.jai\";\nB :: #import,file \"/two/module.jai\";\nmain :: () {\n    v := A.make();\n    B.take(*v);\n}\n",
        ),
        (
            "/one/module.jai",
            "Vec2 :: struct { x: s64; }\nmake :: () -> Vec2 { v: Vec2; return v; }\n",
        ),
        (
            "/two/module.jai",
            "Vec2 :: struct { x: s64; }\ntake :: (v: *Vec2) {}\n",
        ),
    ]);

    assert!(
        printed.contains("one/module.jai:1:") && printed.contains("two/module.jai:1:"),
        "{printed}"
    );
}

#[test]
fn types_with_different_names_get_no_such_note() {
    let d = error_of(&[(
        "/main.jai",
        "P :: struct { x: s64; }\nQ :: struct { x: s64; }\ntake :: (q: Q) {}\nmain :: () {\n    p: P;\n    take(p);\n}\n",
    )]);

    assert!(!notes(&d).contains("`Q` is declared here"), "{}", notes(&d));
}

/// The printed error of `main`'s body `body`, after two modules that each declare `Vec2` and
/// `Id` and make one.
fn between_modules(body: &str) -> String {
    let main = format!(
        "A :: #import,file \"/one/module.jai\";\nB :: #import,file \"/two/module.jai\";\nHolder :: struct {{ v: B.Vec2; }}\nmain :: () {{\n{body}\n}}\n"
    );
    let module = "Vec2 :: struct { x: s64; }\nId :: #type,distinct s64;\nmake :: () -> Vec2 { v: Vec2; return v; }\nmake_id :: () -> Id { return 1; }\n";

    printed(&[
        ("/main.jai", &main),
        ("/one/module.jai", module),
        ("/two/module.jai", module),
    ])
}

#[track_caller]
fn names_both_files(body: &str) {
    let printed = between_modules(body);

    assert!(
        printed.contains("one/module.jai:") && printed.contains("two/module.jai:"),
        "{printed}"
    );
}

#[test]
fn assignments_and_initializations_name_both_declarations() {
    names_both_files("    w: B.Vec2;\n    w = A.make();");
    names_both_files("    w: B.Vec2 = A.make();");
}

#[test]
fn returns_name_both_declarations() {
    names_both_files("    f :: () -> B.Vec2 { return A.make(); }\n    f();");
}

#[test]
fn operands_name_both_declarations() {
    names_both_files("    a := A.make();\n    b := B.make();\n    c := a == b;");
}

#[test]
fn struct_literal_fields_and_array_elements_name_both_declarations() {
    names_both_files("    h := Holder.{ v = A.make() };");
    names_both_files("    xs: [1] B.Vec2 = .[A.make()];");
}

#[test]
fn casts_name_both_declarations() {
    names_both_files("    a := A.make();\n    b := cast(B.Vec2) a;");
}

#[test]
fn distinct_types_name_both_declarations() {
    names_both_files("    i: B.Id = A.make_id();");
}
