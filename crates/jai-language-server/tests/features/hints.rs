//! Inlay hints over text that no longer parses.
use jai_language_server::{Position, Range, TextChange};

use super::{session, uri};

#[test]
fn a_hint_kept_over_a_syntax_error_inserts_where_it_is_shown() {
    let mut s = session();
    let text = "N :: 1 + 2;\nmain :: () {\n    x := N;\n}\n";
    let all = Range {
        start: Position {
            line: 0,
            character: 0,
        },
        end: Position {
            line: 20,
            character: 0,
        },
    };

    s.open(uri(), 1, text.into()).unwrap();
    s.inlay_hints(&uri(), all).unwrap();

    let broken = format!("\n\n{text}(\n");

    s.change(
        &uri(),
        2,
        &[TextChange {
            range: None,
            range_length: None,
            text: broken,
        }],
    )
    .unwrap();

    let hints = s.inlay_hints(&uri(), all).unwrap();

    assert!(hints.iter().any(|h| h.text_edit.is_some()), "{hints:?}");

    for hint in &hints {
        if let Some(edit) = &hint.text_edit {
            assert_eq!(edit.range.start, hint.position, "{hints:?}");
        }
    }
}
