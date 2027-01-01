//! A polymorph's `$T` names another type in each instance. Hover and go to definition list
//! every one: they used to answer for whichever instance had been checked first, which an edit
//! or an earlier request changes.
use test_support::lsp::server::Setup;

const PROGRAM: &str = "First :: struct { a: int; }
Second :: struct { b: bool; }

take :: (value: $V) {}

each :: ($T: Type) {
    value: T;
    take(value);
}

main :: () {
    each(Second);
    each(First);
}
";

#[test]
fn hover_and_definition_name_the_type_of_every_instance() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);

    let use_site = main.position("value: |T;");
    let written = [main.position("struct { a"), main.position("struct { b")];
    let found = server.definition(&main, use_site);
    let starts: Vec<_> = found.iter().map(|location| location.range.start).collect();

    assert_eq!(starts, written, "{found:?}");

    // The parameter is its own declaration, and hovers like a use of it.
    for site in [use_site, main.position("T: Type")] {
        let value = server.hover(&main, site).text;
        let first = value.find("a: s64").expect(&value);
        let second = value.find("b: bool").expect(&value);

        assert!(first < second, "not in the order written: {value}");
    }
}
