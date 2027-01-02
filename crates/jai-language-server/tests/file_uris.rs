//! Original URI/path boundary fixtures; no library API assumptions or program execution.

use test_support::lsp::server::Setup;

#[test]
fn definition_and_hierarchy_encode_reserved_native_filename_characters() {
    let mut server = Setup::lean().start();
    let main = server.open("main #%?é.jai", "target :: () {}\nmain :: () { target(); }");

    assert_eq!(main.uri(), "file:///lsp-test/main%20%23%25%3F%C3%A9.jai");
    server.hover(&main, "target();");

    let definitions = server.definition(&main, "target();");

    assert_eq!(definitions.len(), 1, "{definitions:?}");
    assert_eq!(definitions[0].uri, main.uri());

    let hierarchy = server.call_hierarchy(&main, "target();");

    assert_eq!(hierarchy.len(), 1, "{hierarchy:?}");
    assert_eq!(hierarchy[0].uri, main.uri());
}

#[test]
fn load_links_and_cross_file_definitions_use_encoded_destinations() {
    let mut server = Setup::lean().start();
    let helper = server.open("helper #%é.jai", "answer :: 42;");

    assert_eq!(helper.uri(), "file:///lsp-test/helper%20%23%25%C3%A9.jai");
    let main = server.open(
        "main.jai",
        "#load \"helper #%é.jai\";\nmain :: () { value := answer; }",
    );
    let targets: Vec<String> = server
        .document_links(&main)
        .into_iter()
        .map(|(_, target)| target)
        .collect();

    assert_eq!(targets, [helper.uri()]);

    let definitions = server.definition(&main, "answer;");

    assert_eq!(definitions.len(), 1, "{definitions:?}");
    assert_eq!(definitions[0].uri, helper.uri());
}

#[test]
fn auto_import_keeps_authored_docs_for_encoded_module_directory() {
    let mut server = Setup::lean().start();

    server.open(
        "modules/Documented #%é/module.jai",
        "/// A visible record.\nVisible_Record :: struct { value: int; }",
    );
    let main = server.open("main.jai", "main :: () { value: Visible_; }");
    let list = server.completion(&main, "Visible_|;");
    let item = list.item("Visible_Record");

    assert!(
        item.additional_edits
            .iter()
            .any(|edit| edit.text.contains("#import \"Documented #%é\";")),
        "{item:?}"
    );
    assert!(
        item.documentation
            .as_ref()
            .unwrap()
            .contains("A visible record."),
        "{item:?}"
    );
}
