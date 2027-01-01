//! Hovering a field of a generic struct nothing instantiates still shows the field, not the
//! note about syntax-only declarations.
use test_support::lsp::position;
use test_support::lsp::server::{Expect::*, Setup};

const PROGRAM: &str = "Box :: struct(T: Type) {
    count: int;
    item: T;
    label: string = \"box\";
}

main :: () {}
";

const SYNTAX_ONLY: &str = "Source syntax declaration";

#[test]
fn a_field_of_an_unused_generic_struct() {
    for field in ["count: int", "item: T", "label: string"] {
        let (mut server, main) = Setup::stdlib().open(PROGRAM);

        server.hover(&main, field).check(&[Lacks(SYNTAX_ONLY)]);
    }
}

#[test]
fn the_field_shows_its_type() {
    for (field, shown) in [("count: int", "int"), ("item: T", "T")] {
        let (mut server, main) = Setup::stdlib().open(PROGRAM);

        server.hover(&main, field).check(&[Has(shown)]);
    }
}

#[test]
fn the_type_parameter_of_a_generic_struct_has_a_hover() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);

    server
        .hover(&main, "T: Type")
        .check(&[Has("T"), Lacks(SYNTAX_ONLY)]);
}

#[test]
fn the_type_parameter_has_a_hover_after_every_other_name_was_asked() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);

    for offset in (0..PROGRAM.len()).filter(|i| PROGRAM.is_char_boundary(*i)) {
        let _ = server.try_hover(&main, position(PROGRAM, offset));
    }

    server.hover(&main, "T: Type").check(&[Has("T")]);
}
