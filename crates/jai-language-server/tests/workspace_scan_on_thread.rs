//! With the workspace's files scanned on a thread of their own, a request that reads the project
//! while they are scanned is answered once the scan is done, never dropped.
use std::sync::mpsc::channel;
use std::time::Duration;

use jai_language_server::{DocumentUri, JsonSession, Limits};
use serde_json::{Value, json};
use test_support::lsp::lean_environment;

fn send(json: &mut JsonSession, message: &Value) -> Vec<Value> {
    json.handle_json(&message.to_string())
        .unwrap()
        .iter()
        .map(|m| serde_json::from_str(m).unwrap())
        .collect()
}

#[test]
fn a_hover_asked_while_the_workspace_is_scanned_is_answered_once_it_is() {
    let root = std::env::temp_dir().join(format!("jailsp-scan-hover-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);

    std::fs::create_dir_all(&root).unwrap();
    let text = "#load \"part.jai\";\nmain :: () { x := answer; }\n";

    std::fs::write(root.join("main.jai"), text).unwrap();
    std::fs::write(root.join("part.jai"), "answer :: 42;\n").unwrap();
    let mut json = JsonSession::new(Limits::default(), lean_environment());
    let (wake, woken) = channel();

    json.compile_on_workers(std::sync::Arc::new(move || {
        let _ = wake.send(());
    }));
    let folder = DocumentUri::from_path(&root).unwrap();
    let uri = DocumentUri::from_path(&root.join("main.jai")).unwrap();
    let (folder, uri) = (folder.as_str(), uri.as_str());

    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "capabilities": {}, "workspaceFolders": [{"uri": folder, "name": "scan"}]}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri, "languageId": "jai", "version": 1, "text": text}}}),
    );
    let mut messages = send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 2, "method": "textDocument/hover", "params": {
            "textDocument": {"uri": uri}, "position": {"line": 1, "character": 18}}}),
    );

    let answer = loop {
        if let Some(found) = messages.iter().find(|m| m["id"] == 2) {
            break found.clone();
        }

        woken
            .recv_timeout(Duration::from_secs(60))
            .expect("the scan or a compile wakes the loop");
        messages = json
            .compiles_landed()
            .unwrap()
            .iter()
            .map(|m| serde_json::from_str(m).unwrap())
            .collect();
    };

    assert!(answer["result"].to_string().contains("answer"), "{answer}");
    let _ = std::fs::remove_dir_all(&root);
}
