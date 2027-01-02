//! Nothing is linked without a compile of the text.

use jai_language_server::{DocumentUri, Position, Session};
use test_support::lsp::{file_uri, lean_session};

use crate::linked_editing::SOURCE;

fn open() -> (Session, DocumentUri) {
    let mut session = lean_session();
    let uri = file_uri("/linked/main.jai");

    session.open(uri.clone(), 1, SOURCE.into()).unwrap();
    (session, uri)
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
