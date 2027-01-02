//! A constant declared in a polymorphic struct (`count :: N;`) is reached through an instance
//! like any field: definition, hover and references land on the declaration in the struct.
use test_support::lsp::server::{Expect, Location, Setup};

const PROGRAM: &str = "\
Buf :: struct($N: int) {
    count :: N;
    data: [N] u8;
}

main :: () {
    b: Buf(4);
    x := b.count;
    y := b.data;
}
";

fn lines(found: &[Location]) -> Vec<u32> {
    let mut lines: Vec<u32> = found.iter().map(|l| l.range.start.line).collect();

    lines.sort_unstable();
    lines.dedup();
    lines
}

#[test]
fn go_to_definition_of_a_constant_reaches_the_declaration() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);
    let found = server.definition(&main, "b.|count");

    assert_eq!(lines(&found), [1], "{found:?}");
}

#[test]
fn go_to_definition_of_a_field_still_works() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);
    let found = server.definition(&main, "b.|data");

    assert_eq!(lines(&found), [2], "{found:?}");
}

#[test]
fn hover_on_a_constant_shows_it() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);

    server
        .hover(&main, "b.|count")
        .check(&[Expect::Is("count : s64 : 4")]);
}

#[test]
fn completion_offers_the_constants_of_a_using_base() {
    const SOURCE: &str = "\
Plane :: struct(data_type: Type) {}

Grid :: struct(T: Type) {
    using #as _base :: Plane(T).{};
    cells: [4] T;
}

get :: (a: *Grid, v: a.data_type) {}

main :: () {}
";

    let (mut server, main) = Setup::stdlib().open(SOURCE);

    server
        .completion(&main, "a.|data_type")
        .check(&["data_type"], &[]);
}

#[test]
fn references_of_a_constant_include_the_declaration_and_the_use() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);
    let refs = server.references(&main, "b.|count");

    assert_eq!(lines(&refs), [1, 7], "{refs:?}");
}
