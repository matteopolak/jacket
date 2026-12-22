//! A polymorph's `$T` names another type in each instance. Hover and go to definition list
//! every one: they used to answer for whichever instance had been checked first, which an edit
//! or an earlier request changes.
use test_support::lsp::{at, at_offset, open, uri};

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
    let s = open(PROGRAM);

    let use_site = at_offset(PROGRAM, "value: T;", 7);
    let written = [at(PROGRAM, "struct { a"), at(PROGRAM, "struct { b")];
    let defs = s.definition(&uri(), use_site).unwrap();
    let starts: Vec<_> = defs.iter().map(|d| d.range.start).collect();

    assert_eq!(starts, written, "{defs:?}");

    // The parameter is its own declaration, and hovers like a use of it.
    for site in [use_site, at(PROGRAM, "T: Type")] {
        let value = s
            .hover(&uri(), site)
            .unwrap()
            .expect("hover")
            .contents
            .value;
        let first = value.find("a: s64").expect(&value);
        let second = value.find("b: bool").expect(&value);

        assert!(first < second, "not in the order written: {value}");
    }
}
