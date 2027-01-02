//! A local name and its uses are edited together; nothing else is linked.
use jai_language_server::{DocumentUri, Position, Session};
use test_support::lsp::server::{Doc, Server, Setup};
use test_support::lsp::{file_uri, lean_session};

const SOURCE: &str = "\
Thing :: struct { count: int; }
total := 10;
main :: (limit: int) {
    sum := limit + 1;
    other := sum * 2;
    t: Thing;
    t.count = sum;
    print(\"%\", other);
}
";

fn open() -> (Session, DocumentUri) {
    let mut session = lean_session();
    let uri = file_uri("/linked/main.jai");

    session.open(uri.clone(), 1, SOURCE.into()).unwrap();
    (session, uri)
}

/// Where the ranges linked with what is at `cursor` start.
fn lines(server: &mut Server, doc: &Doc, cursor: &str) -> Vec<(u32, u32)> {
    server
        .linked_editing_ranges(doc, cursor)
        .iter()
        .map(|r| (r.start.line, r.start.character))
        .collect()
}

#[test]
fn a_local_and_its_uses_are_linked_from_any_of_them() {
    let (mut server, main) = Setup::lean().open(SOURCE);
    let expected = vec![(3, 4), (4, 13), (6, 14)];

    for cursor in ["s|um :=", "other := |sum", "t.count = su|m"] {
        assert_eq!(lines(&mut server, &main, cursor), expected, "{cursor}");
    }
}

#[test]
fn a_parameter_is_linked_with_its_uses() {
    let (mut server, main) = Setup::lean().open(SOURCE);

    assert_eq!(lines(&mut server, &main, "(|limit"), [(2, 9), (3, 11)]);
}

#[test]
fn globals_members_and_types_are_not_linked() {
    let (mut server, main) = Setup::lean().open(SOURCE);

    for (cursor, what) in [
        ("to|tal :=", "a global"),
        ("t.|count", "a member"),
        ("t:| Thing;", "a type"),
        ("T|hing ::", "a declaration"),
    ] {
        assert!(lines(&mut server, &main, cursor).is_empty(), "{what}");
    }
}

#[test]
fn without_a_compile_of_the_text_nothing_is_linked() {
    let (session, uri) = open();

    session.defer_compiles(true);
    let compiles = session.compile_counts().0;

    assert!(
        session
            .linked_editing_ranges(
                &uri,
                Position {
                    line: 3,
                    character: 5
                }
            )
            .unwrap()
            .is_empty()
    );
    assert_eq!(session.compile_counts().0, compiles, "no compile");
}
