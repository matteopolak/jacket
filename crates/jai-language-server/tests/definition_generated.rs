//! Go to definition on members reached through `using` paths and on declarations that
//! `#insert`ed text generates.
use test_support::lsp::server::Setup;

/// The one definition found at `cursor` must be on a line of `source` that `expected` accepts.
#[track_caller]
fn check(source: &str, cursor: &str, expected: impl Fn(&str) -> bool) {
    let (mut server, main) = Setup::lean().open(source);
    let found = server.definition(&main, cursor);

    assert_eq!(found.len(), 1, "{cursor:?} in {source}\n{found:?}");

    let line = source
        .lines()
        .nth(found[0].range.start.line as usize)
        .unwrap();

    assert!(
        expected(line),
        "{cursor:?} in {source}\nwent to the line {line:?}: {found:?}"
    );
}

#[test]
fn a_member_reached_through_a_using_path() {
    check(
        "Desc :: struct { width: int; height: int; }\n\
         Tex :: struct { desc: Desc; }\n\
         Tex2D :: struct { texture: Tex; using,only(width, height) texture.desc; }\n\
         main :: () { t: Tex2D; t.height = 7; }",
        "t.|height =",
        |line| line.starts_with("Desc ::"),
    );
}

#[test]
fn a_field_an_insert_in_a_struct_body_generates() {
    check(
        "Fields :: struct {\n\
             #insert \"alpha: int; beta: int;\";\n\
         }\n\
         main :: () { f: Fields; f.alpha = 3; }",
        "f.|alpha =",
        |line| line.contains("#insert"),
    );
}

#[test]
fn a_procedure_a_file_scope_insert_generates() {
    check(
        "generate :: () -> string { return \"update :: (x: int) {}\"; }\n\
         #insert #run generate();\n\
         main :: () { update(1); }",
        "update(1)",
        |line| line.contains("#insert"),
    );
}
