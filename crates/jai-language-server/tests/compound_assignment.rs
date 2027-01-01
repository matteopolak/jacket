//! Hover and definition on the target of a compound assignment (`p.x += 1`).
use test_support::lsp::server::Setup;

const PROGRAM: &str = "Counter :: struct { next: int; }

bump :: (counter: *Counter) {
    counter.next += 1;
}

main :: () {
    c: Counter;
    bump(*c);
}
";

/// Through a pointer the target is evaluated once, into a hidden local; that local is the
/// compiler's, so the name the user wrote is what hover and definition describe.
#[test]
fn the_target_through_a_pointer_is_the_users_name() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);
    let use_site = "counter.next +=";
    let hover = server.hover(&main, use_site);

    assert!(hover.text.contains("counter"), "{PROGRAM}\n{hover:?}");
    assert!(!hover.text.contains('\0'), "{PROGRAM}\n{hover:?}");
    assert!(
        hover.range.end.character > hover.range.start.character,
        "{PROGRAM}\n{hover:?}"
    );
    let definition = server.definition(&main, use_site);

    assert_eq!(definition.len(), 1, "{PROGRAM}\n{definition:?}");
    assert_eq!(
        definition[0].range.start,
        main.position("counter: *Counter"),
        "{PROGRAM}"
    );
}
