//! A procedure's parameter hovers and goes to its own declaration inside the procedure, whether
//! or not a `#bake_arguments` copy of the body (which binds the parameter as a constant) was
//! checked before or after the procedure itself.
use test_support::lsp::server::{Expect::*, Setup};

const BAKE_AFTER: &str = "weighted :: (a: int, b: int) -> int {
    return a * 10 + b;
}
weighted_a :: #bake_arguments weighted(a = 1);
weighted_ab :: #bake_arguments weighted(a = 1, b = 2);

main :: () { x := weighted_a(2); z := weighted_ab(); }
";

const BAKE_BEFORE: &str = "weighted_a :: #bake_arguments weighted(a = 1);
weighted :: (a: int, b: int) -> int {
    return a * 10 + b;
}

main :: () { x := weighted_a(2); }
";

/// The parameter in the body of `weighted`, with library bodies deferred and checked.
fn check(program: &str) {
    for setup in [Setup::stdlib().check_library_bodies(), Setup::stdlib()] {
        let (mut server, main) = setup.open(program);

        server.hover(&main, "a * 10").check(&[Is("a: s64")]);

        let found = server.definition(&main, "a * 10");
        let starts: Vec<_> = found.iter().map(|location| location.range.start).collect();

        assert_eq!(starts, [main.position("a: int")], "{program}");
    }
}

#[test]
fn a_parameter_in_its_own_body_is_not_the_baked_constant() {
    check(BAKE_AFTER);
}

#[test]
fn the_answer_does_not_depend_on_where_the_bake_is() {
    check(BAKE_BEFORE);
}
