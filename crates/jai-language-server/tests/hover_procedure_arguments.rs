//! A struct instantiated with procedure arguments spells them by name in its hover, the same in
//! every run.
use test_support::lsp::{at, open, uri};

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
    let s = open(PROGRAM);
    let text = s
        .hover(&uri(), at(PROGRAM, "_t: Trait"))
        .unwrap()
        .expect("hover")
        .contents
        .value;

    assert!(text.contains("Trait(Thing, thing_get)"), "{text}");
    assert!(!text.contains("proc#"), "{text}");
}
