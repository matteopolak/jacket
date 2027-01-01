//! A note that only a generic instance made from a library body the editor check leaves
//! unchecked reads still leads to that reader: the body is checked for the request.
use test_support::lsp::server::Setup;

#[test]
fn a_note_read_by_a_generic_instance_in_a_skipped_body_leads_to_its_reader() {
    let folder = test_support::repo::root().join("examples/http");
    let notes = folder.join("notes.jai");
    let mut server = Setup::stdlib().workspace_at(&folder).start();
    let doc = server.open(
        notes.to_str().unwrap(),
        &std::fs::read_to_string(&notes).unwrap(),
    );
    let found = server.definition(&doc, "done: bool; @|json(default)");

    assert!(
        found
            .iter()
            .any(|l| l.uri.contains("internal/derive-core/core.jai")),
        "{found:?}"
    );
}
