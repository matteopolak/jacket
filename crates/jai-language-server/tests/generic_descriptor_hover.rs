//! Making the runtime descriptor of a generic struct declares nothing for the editor: its
//! parameters read the same after an edit as in a fresh session.
use test_support::lsp::server::{Doc, Server, Setup};

fn program(q: u32) -> String {
    format!(
        "#import \"Basic\";\nBox :: struct(Item: Type) {{ slot: Item; }}\nmain :: () {{\n    a := type_info(Box(u8)).polymorph_source_struct;\n    q := {q};\n}}\n"
    )
}

fn parameter_hover(server: &mut Server, doc: &Doc) -> String {
    server.hover(doc, "struct(|Item").text
}

#[test]
fn a_generic_parameter_hovers_alike_after_an_edit_beside_type_info() {
    let (mut edited, mut doc) = Setup::stdlib().open(&program(1));
    let _ = parameter_hover(&mut edited, &doc);

    edited.replace(&mut doc, &program(2));

    let (mut fresh, fresh_doc) = Setup::stdlib().open(&program(2));

    assert_eq!(
        parameter_hover(&mut edited, &doc),
        parameter_hover(&mut fresh, &fresh_doc)
    );
}
