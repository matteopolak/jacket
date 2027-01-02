//! Go to declaration and go to definition both stop at the name's own declaration (an alias), go
//! to implementation lists the procedures with a body that share the name.
use test_support::lsp::server::{Doc, Location, Server, Setup};
use test_support::lsp::{file_uri, lean_session, position};

const SOURCE: &str = "\
Alias :: helper;
helper :: (a: int) -> int { return a; }
helper :: (a: float) -> float { return a; }
ext :: (x: int) -> int #foreign lib \"ext\";
Count :: struct { n: int; }
main :: () {
    Alias(1);
    helper(2);
    ext(3);
}
";

fn open() -> (Server, Doc) {
    Setup::lean().open(SOURCE)
}

fn lines(found: &[Location]) -> Vec<u32> {
    found.iter().map(|l| l.range.start.line).collect()
}

#[test]
fn declaration_and_definition_of_an_alias_are_the_alias() {
    let (mut server, main) = open();

    assert_eq!(lines(&server.declaration(&main, "Al|ias(1)")), [0]);
    assert_eq!(lines(&server.definition(&main, "Al|ias(1)")), [0]);
    // The target named on the alias line reaches its overloads.
    assert_eq!(lines(&server.definition(&main, "Alias :: hel|per")), [1, 2]);
}

#[test]
fn declaration_of_a_plain_name_is_its_declaration() {
    let (mut server, main) = open();

    assert_eq!(lines(&server.declaration(&main, "e|xt(3)")), [3]);
}

#[test]
fn implementation_lists_every_overload_with_a_body() {
    let (mut server, main) = open();
    let from_call = server.implementation(&main, "he|lper(2)");

    assert_eq!(lines(&from_call), [1, 2]);
    let from_declaration = server.implementation(&main, "he|lper :: (a: float)");

    assert_eq!(lines(&from_declaration), [1, 2]);
}

#[test]
fn a_foreign_procedure_and_a_type_have_no_implementation() {
    let (mut server, main) = open();

    assert!(server.implementation(&main, "e|xt(3)").is_empty());
    assert!(server.implementation(&main, "C|ount ::").is_empty());
}

#[test]
fn neither_compiles_in_a_request() {
    let mut session = lean_session();
    let uri = file_uri("/nav/main.jai");
    let at =
        |marker: &str, offset: usize| position(SOURCE, SOURCE.find(marker).expect(marker) + offset);

    session.open(uri.clone(), 1, SOURCE.into()).unwrap();
    session.defer_compiles(true);
    let compiles = session.compile_counts().0;

    session.declaration(&uri, at("Alias(1)", 2)).unwrap();
    session.implementation(&uri, at("helper(2)", 2)).unwrap();
    assert_eq!(session.compile_counts().0, compiles);
}
