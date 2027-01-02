//! An edit makes one copy of the document's text and hashes it once, however many documents
//! are open and however many requests follow.
use jai_language_server::{DocumentUri, Session, TextChange};
use test_support::lsp::{project, session, uri_of};

fn type_at(s: &mut Session, uri: &DocumentUri, version: i32, line: u32, text: &str) {
    s.change(
        uri,
        version,
        &[TextChange {
            range: Some(jai_language_server::Range {
                start: jai_language_server::Position {
                    line,
                    character: 0,
                },
                end: jai_language_server::Position {
                    line,
                    character: 0,
                },
            }),
            range_length: None,
            text: text.into(),
        }],
    )
    .unwrap();
}

#[test]
fn an_edit_copies_and_hashes_its_document_once() {
    let big = format!("{}main :: () {{ x := 1; }}\n", "// padding\n".repeat(2000));
    let files: Vec<(String, String)> = (0..4)
        .map(|n| (format!("f{n}.jai"), big.replace('1', &n.to_string())))
        .collect();
    let refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    let dir = project("text-work", &refs);
    let mut s = session();
    let uris: Vec<DocumentUri> = files.iter().map(|(n, _)| uri_of(&dir.join(n))).collect();

    for (n, (uri, (_, text))) in uris.iter().zip(&files).enumerate() {
        s.open(uri.clone(), 1, text.clone()).unwrap();
        assert!(s.diagnostics(uri).is_ok(), "{n}");
    }

    let before = s.text_work();

    type_at(&mut s, &uris[0], 2, 0, "// typed\n");
    let edited = s.text_work();
    let len = big.len() + "// typed\n".len();

    assert_eq!(
        edited.hashes - before.hashes,
        1,
        "the edited document is hashed, once"
    );
    assert_eq!(edited.hashed_bytes - before.hashed_bytes, len);
    // The text being edited, once into a working buffer and once into the shared text; the
    // other documents, the parse and the requests share it.
    assert_eq!(edited.copied_bytes - before.copied_bytes, big.len() + len);
    // What the editor asks after each keystroke.
    let _ = s.diagnostics(&uris[0]).unwrap();
    let _ = s.semantic_tokens(&uris[0]).unwrap();
    let _ = s.hover(
        &uris[0],
        jai_language_server::Position {
            line: 2001,
            character: 1,
        },
    );
    let after = s.text_work();

    assert_eq!(
        after.copied_bytes, edited.copied_bytes,
        "no request copies a document"
    );
}
