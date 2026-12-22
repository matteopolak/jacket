//! An `#import` whose arguments are refused loads nothing, and checking the bodies after an
//! edit has to end all the same.
use jai_language_server::{Position, Range, TextChange};
use test_support::lsp::{session, uri};

#[test]
fn an_edit_beside_a_refused_import_argument_is_answered() {
    let text = "Mod :: #import,string \"#module_parameters(FLAG := false);\\nvalue :: 1;\"(MISSING = true);\n\nmain :: () {}\n";
    let mut s = session();

    s.open(uri(), 1, text.into()).unwrap();

    let start = Position {
        line: 0,
        character: 0,
    };

    s.change(
        &uri(),
        2,
        &[TextChange {
            range: Some(Range {
                start,
                end: start,
            }),
            range_length: None,
            text: "\n".into(),
        }],
    )
    .unwrap();

    let found = s.diagnostics(&uri()).unwrap();

    assert!(
        found.iter().any(|d| d.message.contains("`MISSING`")),
        "{found:?}"
    );
}
