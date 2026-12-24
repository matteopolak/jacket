//! Typing inside a procedure body keeps the diagnostics of the rest of the file: the playground's
//! language server answers as a fresh check of the same text does.
use std::collections::BTreeMap;

use jai_language_server::{DocumentUri, Limits, Position, Range, Session, TextChange};

const PROGRAM: &str = "\
A :: #import \"Objective_C/AppKit\";

probe :: #library,system \"appkit_metal_contract_probe\";
native_flag :: (index: u32) -> u64 #foreign probe \"binding_collection_value\";
libc :: #library,system \"c\";

#import \"internal/libc\";

abort :: c_abort;

main :: () {
    values: [] A.NSWindowCollectionBehavior = .[
        .NSWindowCollectionBehaviorDefault,
        ., .NSWindowCollectionBehaviorIgnoresCycle];

    for values {
        if cast(u64) it != native_flag(cast(u32) it_index) abort();
    }
}
";

fn session(text: &str) -> (Session, DocumentUri) {
    let uri = DocumentUri::parse("file:///workspace/main.jai").unwrap();
    let mut session = Session::new(
        Limits::default(),
        jai_wasm::lsp_environment(&BTreeMap::new()),
    );

    session.set_check_time_limit(0.0);
    session.open(uri.clone(), 1, text.into()).unwrap();
    (session, uri)
}

fn position(text: &str, at: usize) -> Position {
    Position {
        line: text[..at].matches('\n').count() as u32,
        character: (at - text[..at].rfind('\n').map_or(0, |n| n + 1)) as u32,
    }
}

/// `abort :: c_abort;` names an unknown identifier, and `main` calls `abort`. Typing in `main`
/// checked that body again and reported the constant's error a second time, without the help
/// line the first one carries.
#[test]
fn typing_in_a_body_does_not_repeat_the_error_of_a_constant_it_uses() {
    let (mut live, uri) = session(PROGRAM);
    let mut text = PROGRAM.to_owned();
    let mut at = text.find(",\n        ., ").unwrap() + 11;
    let mut version = 1;

    let _ = live.diagnostics(&uri);

    for typed in [
        "N", "S", "Wind", "o", "w", "C", "o", "l", "l", "e", "c", "t", "i", "o", "n", "B",
    ] {
        let place = position(&text, at);
        let change = TextChange {
            range: Some(Range {
                start: place,
                end: place,
            }),
            range_length: None,
            text: typed.into(),
        };

        text.insert_str(at, typed);
        at += typed.len();
        version += 1;
        live.change(&uri, version, &[change]).unwrap();

        let (fresh, fresh_uri) = session(&text);
        let now = live.diagnostics(&uri).unwrap();
        let expected = fresh.diagnostics(&fresh_uri).unwrap();

        assert_eq!(now, expected, "after typing {typed:?}");
    }
}
