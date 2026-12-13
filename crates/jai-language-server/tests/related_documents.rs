//! A pull of one open file carries the reports of the other open files for a client that takes
//! them (`relatedDocumentSupport`), so an edit in a file shows in the files that load it for a
//! client that pulls only the file it edited.
use jai_language_server::{JsonSession, Limits};
use serde_json::{Value, json};
use test_support::lsp::{environment, project, uri_of};

fn send(json: &mut JsonSession, message: &Value) -> Vec<Value> {
    json.handle_json(&message.to_string())
        .unwrap()
        .iter()
        .map(|m| serde_json::from_str(m).unwrap())
        .collect()
}

const LIB: &str = "value :: () -> int {\n    return 1;\n}\n";
const CHANGED: &str = "value :: () -> string {\n    return \"a\";\n}\n";
const MAIN: &str = "#load \"lib.jai\";\n\nmain :: () {\n    n: int = value();\n}\n";

/// The report of a pull of `lib.jai` after an unsaved edit to it, from a client whose diagnostic
/// capability is `capability`, and the uri of `main.jai`.
fn pull_after_edit(capability: Value) -> (Value, String) {
    let dir = project("related-documents", &[("lib.jai", LIB), ("main.jai", MAIN)]);
    let lib = uri_of(&dir.path().join("lib.jai")).as_str().to_string();
    let main = uri_of(&dir.path().join("main.jai")).as_str().to_string();
    let mut json = JsonSession::with_environment(Limits::default(), environment());

    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "capabilities": {"textDocument": {"diagnostic": capability}},
            "workspaceFolders": [{"uri": uri_of(dir.path()).as_str(), "name": "w"}]}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );

    for (uri, text) in [(&lib, LIB), (&main, MAIN)] {
        send(
            &mut json,
            &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
                "textDocument": {"uri": uri, "languageId": "jai", "version": 1, "text": text}}}),
        );
    }

    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
            "textDocument": {"uri": lib, "version": 2},
            "contentChanges": [{"text": CHANGED}]}}),
    );
    let answers = send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 2, "method": "textDocument/diagnostic", "params": {
            "textDocument": {"uri": lib}}}),
    );
    let report = answers
        .iter()
        .find(|m| m["id"] == 2)
        .unwrap_or_else(|| panic!("the pull was not answered: {answers:?}"));

    (report["result"].clone(), main)
}

#[test]
fn a_pull_carries_the_files_that_load_the_edited_one_for_a_client_that_takes_them() {
    let (report, main) = pull_after_edit(json!({"relatedDocumentSupport": true}));
    let related = &report["relatedDocuments"][&main];

    assert_eq!(report["kind"], "full", "{report}");
    assert_eq!(related["kind"], "full", "{report}");
    assert!(
        related["items"]
            .as_array()
            .is_some_and(|items| items.iter().any(|d| d["severity"] == 1)),
        "main.jai shows the type error the edit caused: {report}"
    );
}

#[test]
fn a_pull_from_a_client_that_does_not_take_them_carries_none() {
    let (report, _) = pull_after_edit(json!({}));

    assert!(report.get("relatedDocuments").is_none(), "{report}");
}
