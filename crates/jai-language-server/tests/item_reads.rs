//! Call hierarchy, selection ranges and refactorings read the items they work on, not the file:
//! after an edit of a long file a request reads a number of items that does not grow with it.
use jai_language_server::{Range, Session, TextChange};
use jaic::parser::items_read;
use test_support::lsp::{at_offset as at, open, position, uri};

const PROCEDURES: usize = 300;

fn program() -> String {
    let mut text = String::new();

    for n in 0..PROCEDURES {
        text.push_str(&format!(
            "proc_{n} :: (a: int) -> int {{\n    b := a + {n};\n    return b * 2;\n}}\n"
        ));
    }

    text.push_str("main :: () {\n    total := proc_7(1) + proc_8(2);\n}\n");
    text
}

/// A session over [`program`] where the body of `proc_150` was edited, and the new text.
fn edited() -> (Session, String) {
    let text = program();
    let mut s = open(&text);

    s.diagnostics(&uri()).unwrap();
    let at = text.find("b := a + 150;").unwrap() + "b := a + 150".len();
    let edited = text.replace("b := a + 150;", "b := a + 150 + 1;");

    s.change(
        &uri(),
        2,
        &[TextChange {
            range: Some(Range {
                start: position(&text, at),
                end: position(&text, at),
            }),
            range_length: Some(0),
            text: " + 1".into(),
        }],
    )
    .unwrap();

    (s, edited)
}

/// How many items `request` reads.
fn reads(request: impl FnOnce()) -> u64 {
    let before = items_read();

    request();
    items_read() - before
}

/// The item an edit touched and what a request reads of it: far below the file.
const FEW: u64 = 6;

#[test]
fn a_call_hierarchy_request_after_an_edit_reads_the_touched_items() {
    let (s, text) = edited();
    let mut found = Vec::new();
    let read = reads(|| {
        found = s
            .prepare_call_hierarchy(&uri(), at(&text, "proc_150 ::", 2))
            .unwrap();
    });

    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "proc_150");
    assert!(read <= FEW, "{read} items read for a file of {PROCEDURES}");
}

#[test]
fn selection_ranges_after_an_edit_read_the_touched_items() {
    let (s, text) = edited();
    let mut found = Vec::new();
    let read = reads(|| {
        found = s
            .selection_ranges(&uri(), &[at(&text, "a + 150 + 1", 0)])
            .unwrap();
    });
    let mut depth = 0;
    let mut selection = found.first();

    while let Some(range) = selection {
        depth += 1;
        selection = range.parent.as_deref();
    }

    assert!(depth >= 4, "{found:?}");
    assert!(read <= FEW, "{read} items read for a file of {PROCEDURES}");
}

#[test]
fn refactorings_after_an_edit_read_the_touched_items() {
    let (s, text) = edited();
    let a = text.find("a + 150 + 1").unwrap();
    let range = Range {
        start: position(&text, a),
        end: position(&text, a + "a + 150".len()),
    };

    s.diagnostics(&uri()).unwrap();
    let mut found = Vec::new();
    let read = reads(|| found = s.code_actions(&uri(), range).unwrap());

    assert!(
        found
            .iter()
            .any(|a| a.title.starts_with("Extract into variable")),
        "{found:?}"
    );
    assert!(read <= FEW, "{read} items read for a file of {PROCEDURES}");
}
