//! Neither go to declaration nor go to implementation compiles in a request.

use test_support::lsp::{file_uri, lean_session, position};

use crate::declaration_implementation::SOURCE;

#[test]
fn neither_compiles_in_a_request() {
    let mut session = lean_session();
    let uri = file_uri("/nav/main.jai");
    let at =
        |marker: &str, offset: usize| position(SOURCE, SOURCE.find(marker).expect(marker) + offset);

    session.open(uri.clone(), 1, SOURCE.into()).unwrap();
    session.defer_compiles(true);
    let compiles = session.compile_counts().0;

    session.declaration(&uri, at("Alias(1)", 2)).unwrap();
    session.implementation(&uri, at("helper(2)", 2)).unwrap();
    assert_eq!(session.compile_counts().0, compiles);
}
