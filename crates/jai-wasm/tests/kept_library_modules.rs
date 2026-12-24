//! A library module whose compile failed is not replayed from the unit cache, where the failure
//! would be lost: the browser has no OpenGL, so `GL` fails its `#assert` on every compile.
use std::collections::BTreeMap;

use jai_language_server::{DocumentUri, Limits, Session, TextChange};

fn messages(session: &Session, uri: &DocumentUri) -> Vec<String> {
    let found = session.diagnostics(uri).unwrap();

    found.into_iter().map(|d| d.message).collect()
}

fn open(text: &str) -> (Session, DocumentUri) {
    let mut session = Session::new(
        Limits::default(),
        jai_wasm::lsp_environment(&BTreeMap::new()),
    );
    let uri = DocumentUri::parse("file:///workspace/main.jai").unwrap();

    session.set_check_time_limit(0.0);
    session.open(uri.clone(), 1, text.into()).unwrap();

    (session, uri)
}

#[test]
fn an_edit_answers_like_a_fresh_session_when_a_library_module_failed() {
    let before = "#import \"Basic\";\nS :: #import \"Simp\";\nmain :: () {}\n";
    let after = "#import \"Basic\";\nS :: #import \"Simp\";\n";
    let (mut edited, uri) = open(before);
    let _ = messages(&edited, &uri);
    let whole = TextChange {
        range: None,
        range_length: None,
        text: after.into(),
    };

    edited.change(&uri, 2, &[whole]).unwrap();

    let (fresh, _) = open(after);

    assert_eq!(messages(&edited, &uri), messages(&fresh, &uri));
}
