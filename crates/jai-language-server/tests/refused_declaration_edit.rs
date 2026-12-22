//! An edit that cannot be made in the kept compile leaves that compile as it was: the text it
//! checked is answered the same when it comes back. Another open file that does not parse keeps
//! the compile beside the new ones.
use jai_language_server::{DocumentUri, Session, TextChange};
use test_support::lsp::{session, uri};

fn tokens_after(session: &mut Session, version: i32, text: &str) -> Vec<String> {
    let whole = TextChange {
        range: None,
        range_length: None,
        text: text.into(),
    };

    session.change(&uri(), version, &[whole]).unwrap();

    let found = session.semantic_tokens(&uri()).unwrap();

    found.iter().map(|token| format!("{token:?}")).collect()
}

/// The tokens of `original`, then of `original` again after `changed` came and went.
fn there_and_back(original: &str, changed: &str) -> (Vec<String>, Vec<String>) {
    let mut session = session();
    let other = DocumentUri::parse("file:///tmp/half_typed.jai").expect("valid uri");

    session
        .open(
            other,
            1,
            "helper :: () {\n    x :=\n    y := 1;\n}\n".into(),
        )
        .unwrap();
    session.open(uri(), 1, original.into()).unwrap();

    let first = tokens_after(&mut session, 2, original);

    let _ = tokens_after(&mut session, 3, changed);

    (first, tokens_after(&mut session, 4, original))
}

#[test]
fn a_macro_keeps_its_tokens_after_an_edit_of_it_is_taken_back() {
    let program = |body: &str| {
        format!(
            "#import \"Basic\";\n\nrelease :: (pointer: *int) #expand {{\n    free(pointer);\n{body}}}\n"
        )
    };
    let (first, again) =
        there_and_back(&program("    print(\"%\\n\", pointer.*);\n"), &program(""));

    assert_eq!(again, first);
}
