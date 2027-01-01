//! A struct instantiated with procedure arguments spells them by name in its hover, the same in
//! every run.
use test_support::lsp::server::{Expect::*, Setup};

const PROGRAM: &str = "Trait :: struct(type: Type, get: (a: type) -> int) {}

Thing :: struct {
    using #as _t: Trait(#this, thing_get);
    value: int;
}

thing_get :: (t: Thing) -> int { return t.value; }

main :: () { t: Thing; x := t.get(t); }
";

#[test]
fn a_procedure_argument_shows_its_name() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);

    server
        .hover(&main, "_t: Trait")
        .check(&[Has("Trait(Thing, thing_get)"), Lacks("proc#")]);
}
