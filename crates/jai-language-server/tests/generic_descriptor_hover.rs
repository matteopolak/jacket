//! Making the runtime descriptor of a generic struct declares nothing for the editor: its
//! parameters read the same after an edit as in a fresh session.
use jai_language_server::{Position, Session, TextChange};
use test_support::lsp::{session, uri};

fn parameter_hover(session: &Session) -> String {
    let at = Position {
        line: 1,
        character: 14,
    };

    session
        .hover(&uri(), at)
        .unwrap()
        .expect("a hover on the parameter")
        .contents
        .value
}

#[test]
fn a_generic_parameter_hovers_alike_after_an_edit_beside_type_info() {
    let program = |n: u32| {
        format!(
            "#import \"Basic\";\nBox :: struct(Item: Type) {{ slot: Item; }}\nmain :: () {{\n    a := type_info(Box(u8)).polymorph_source_struct;\n    q := {n};\n}}\n"
        )
    };
    let mut edited = session();

    edited.open(uri(), 1, program(1)).unwrap();
    let _ = parameter_hover(&edited);
    let whole = TextChange {
        range: None,
        range_length: None,
        text: program(2),
    };

    edited.change(&uri(), 2, &[whole]).unwrap();

    let mut fresh = session();

    fresh.open(uri(), 1, program(2)).unwrap();

    assert_eq!(parameter_hover(&edited), parameter_hover(&fresh));
}
