//! A call that bakes a defaulted `$` parameter does not declare the callee's `$T` at the call:
//! a type argument whose name starts with `T` still hovers and goes to its own declaration.
use test_support::lsp::server::{Expect::*, Setup};

const PROGRAM: &str = "make :: ($T: Type, $n := 1) -> int { return n; }
Table :: struct (K: Type) { k: K; }

main :: () {
    x := make(Table(int));
}
";

#[test]
fn a_type_argument_is_not_taken_for_the_callees_parameter() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);
    let use_site = "T|able(int)";
    let defs = server.definition(&main, use_site);

    assert_eq!(defs.len(), 1, "{PROGRAM}\n{defs:?}");
    assert_eq!(
        defs[0].range.start,
        main.position("Table ::"),
        "{PROGRAM}\n{defs:?}"
    );
    server
        .hover(&main, use_site)
        .check(&[StartsWith("#scope_export Table(s64) ::")]);
}
