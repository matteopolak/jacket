//! Inlay hints and hovers inside polymorphic procedures nothing instantiates.
use test_support::lsp::server::{Expect::*, Setup};

const PROGRAM: &str = r"find :: (array: [] $T, item: T) -> bool, s64 {
    return false, -1;
}
plain :: (x: int) -> bool, s64 {
    return x > 0, x;
}
add_unique :: (array: *[..] $T, item: T) -> bool, s64 {
    found, index := find(array.*, item);
    ok, at := plain(3);
    return found, index;
}
same :: (v: $U) -> U { return v; }
wrap :: (v: $U) -> [] U { return .[]; }
ptr :: (v: $U) -> *U { return null; }
cb :: (v: $U) -> ((U, U) -> bool) { return null; }
first_match :: (a: [] $T, v: T) -> T { return v; }
rename :: (xs: [] $R, x: R) {
    renamed := first_match(xs, x);
}
forward :: (x: $T) {
    id := same(x);
    list := wrap(x);
    p := ptr(x);
    f := cb(x);
}
";

#[test]
fn uninstantiated_polymorphic_body_hints_use_the_generic_signature() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);
    let hints = server.inlay_hints(&main);

    assert!(
        !hints.iter().any(|(_, label)| label.contains('?')),
        "no hint may be `?`: {hints:?}\n{PROGRAM}"
    );

    // The hint is where the `|` is.
    for (name, want) in [
        ("found|, index :=", ": bool"),
        ("index| :=", ": s64"),
        ("ok|, at", ": bool"),
        ("at| :=", ": s64"),
        ("id| :=", ": T"),
        ("list| :=", ": [] T"),
        ("p| :=", ": *T"),
        ("    f| := cb", ": (T, T) -> bool"),
        ("renamed| :=", ": R"),
    ] {
        let place = main.position(name);
        let label = hints
            .iter()
            .find(|(position, _)| *position == place)
            .map(|(_, label)| label.as_str());

        assert_eq!(label, Some(want), "{name:?}: {hints:?}\n{PROGRAM}");
    }

    for (marker, want) in [
        ("found, index :=", "bool"),
        ("index :=", "s64"),
        ("id :=", "T"),
    ] {
        server.hover(&main, marker).check(&[Has(want), Lacks("?")]);
    }
}

#[test]
fn an_unparenthesised_procedure_type_result_still_gets_a_hint() {
    const TEXT: &str = r"cmp :: (a: int, b: int) -> bool { return a < b; }
pick :: () -> (int, int) -> bool { return cmp; }
main :: () {
    f := pick();
}
";

    let (mut server, main) = Setup::stdlib().open(TEXT);
    let hints = server.inlay_hints(&main);
    let place = main.position("f| :=");
    let label = hints
        .iter()
        .find(|(position, _)| *position == place)
        .map(|(_, label)| label.as_str());

    assert_eq!(label, Some(": (s64, s64) -> bool"), "{TEXT}{hints:?}");
    // The compiler rejects the form; the editor still says so.
    let diagnostics = server.diagnostics(&main);

    assert!(
        diagnostics
            .iter()
            .any(|d| d.message.contains("must be parenthesised")),
        "{TEXT}{diagnostics:?}"
    );
}
