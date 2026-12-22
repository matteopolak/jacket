//! Edits made in a kept compile, each compared with a session opened on the edited text.
use jai_language_server::{DeclarationFallback, DocumentUri, Session, TextChange};
use test_support::lsp::{open_file, position, project};

fn replace(s: &mut Session, uri: &DocumentUri, version: i32, text: &str) {
    s.change(
        uri,
        version,
        &[TextChange {
            range: None,
            range_length: None,
            text: text.into(),
        }],
    )
    .unwrap();
}

/// The diagnostics, semantic tokens and hover at every word of the session's document.
fn answers(s: &Session, uri: &DocumentUri, text: &str) -> Vec<String> {
    let mut out: Vec<String> = s
        .diagnostics(uri)
        .unwrap()
        .iter()
        .map(|d| {
            format!(
                "diagnostic {:?} {:?} {:?} {}",
                d.range, d.severity, d.code, d.message
            )
        })
        .collect();

    out.sort();
    out.extend(
        s.semantic_tokens(uri)
            .unwrap()
            .iter()
            .map(|t| format!("token {t:?}")),
    );

    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let bytes = text.as_bytes();

    for i in 0..bytes.len() {
        if !word(bytes[i]) || (i > 0 && word(bytes[i - 1])) {
            continue;
        }

        let hover = s
            .hover(uri, position(text, i))
            .unwrap()
            .map(|h| h.contents.value);

        out.push(format!("hover at {i}: {hover:?}"));
    }

    out
}

fn assert_fresh(s: &Session, uri: &DocumentUri, text: &str) {
    let dir = project("declaration-syntax-fresh", &[("main.jai", text)]);
    let (fresh, fresh_uri, _) = open_file(&dir, "main.jai");
    let (edited, fresh) = (answers(s, uri, text), answers(&fresh, &fresh_uri, text));
    let differ: Vec<String> = edited
        .iter()
        .filter(|line| !fresh.contains(line))
        .map(|line| format!("edited {line}"))
        .chain(
            fresh
                .iter()
                .filter(|line| !edited.contains(line))
                .map(|line| format!("fresh  {line}")),
        )
        .collect();

    assert!(differ.is_empty(), "{text}\n{}", differ.join("\n"));
    assert_eq!(edited, fresh, "{text}");
}

/// A session on `main` whose program the file belongs to has been compiled and edited once.
fn warm(name: &str, main: &str) -> (test_support::TempDir, Session, DocumentUri) {
    let dir = project(name, &[("main.jai", main)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");

    replace(&mut s, &uri, 2, &main.replace("return 7", "return 8"));
    let _ = s.diagnostics(&uri);

    replace(&mut s, &uri, 3, main);
    let _ = s.diagnostics(&uri);

    (dir, s, uri)
}

/// Each text of `steps` is reached from the one before without checking the program again, and
/// answers as a fresh session does.
pub(crate) fn in_place(name: &str, main: &str, steps: &[String]) {
    let (_dir, mut s, uri) = warm(name, main);
    let compiled = s.compile_counts().0;

    for (version, text) in (4..).zip(steps) {
        replace(&mut s, &uri, version, text);
        assert_fresh(&s, &uri, text);
        assert_eq!(
            s.compile_counts().0,
            compiled,
            "{text}\n{:?}",
            s.compile_work().fallbacks
        );
    }
}

/// The edit to `text` checks the program again for `reason`, and answers as a fresh session does.
pub(crate) fn checked_again(name: &str, main: &str, text: &str, reason: DeclarationFallback) {
    let (_dir, mut s, uri) = warm(name, main);

    replace(&mut s, &uri, 4, text);
    assert_fresh(&s, &uri, text);
    assert_eq!(
        s.compile_work().fallbacks.count(reason),
        1,
        "{text}\n{:?}",
        s.compile_work().fallbacks
    );
}

/// The edit to `text` checks the program again, and answers as a fresh session does. For an edit
/// of a body, whose refusal is not counted by reason.
pub(crate) fn compiled_again(name: &str, main: &str, text: &str) {
    let (_dir, mut s, uri) = warm(name, main);
    let compiled = s.compile_counts().0;

    replace(&mut s, &uri, 4, text);
    assert_fresh(&s, &uri, text);
    assert!(s.compile_counts().0 > compiled, "{text}");
}
