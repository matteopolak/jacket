//! An instance that an edit took away no longer counts as a check of the polymorph's body: the
//! session answers as a fresh one, where nothing checked it.
use jai_language_server::{DocumentUri, Session, TextChange};
use test_support::lsp::{session, uri};

fn messages(session: &Session, uri: &DocumentUri) -> Vec<String> {
    let found = session.diagnostics(uri).unwrap();

    found.into_iter().map(|d| d.message).collect()
}

#[test]
fn removing_the_only_call_of_a_polymorph_answers_like_a_fresh_session() {
    let program = |body: &str| {
        format!(
            "#import \"Basic\";\n\nwiden :: (value: $T) -> s64 {{\n    return cast(s64) value;\n}}\n\nmain :: () {{\n{body}}}\n"
        )
    };
    let (before, after) = (program("    print(\"%\\n\", widen(3));\n"), program("\n"));
    let mut edited = session();

    edited.open(uri(), 1, before).unwrap();
    let _ = messages(&edited, &uri());
    let whole = TextChange {
        range: None,
        range_length: None,
        text: after.clone(),
    };

    edited.change(&uri(), 2, &[whole]).unwrap();

    let mut fresh = session();

    fresh.open(uri(), 1, after).unwrap();

    assert_eq!(messages(&edited, &uri()), messages(&fresh, &uri()));
}
