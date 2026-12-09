//! With the open documents parsed on a thread of their own, a request that comes in right after
//! an edit waits for the edit's parse and answers from the text as edited.
use std::sync::mpsc::channel;
use std::time::Duration;

use jai_language_server::{JsonSession, Limits};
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
fn a_hover_right_after_an_edit_answers_from_the_edited_text() {
    let mut json = JsonSession::with_environment(Limits::default(), lean_environment());
    let (wake, woken) = channel();

    json.compile_on_workers(std::sync::Arc::new(move || {
        let _ = wake.send(());
    }));
    let uri = "file:///parse-on-thread/main.jai";

    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"capabilities": {}}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri, "languageId": "jai", "version": 1,
                "text": "main :: () { first := 1; }\n"}}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
            "textDocument": {"uri": uri, "version": 2},
            "contentChanges": [{"text": "main :: () { second := 1; }\n"}]}}),
    );
    let mut messages = send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 2, "method": "textDocument/hover", "params": {
            "textDocument": {"uri": uri}, "position": {"line": 0, "character": 15}}}),
    );

    let answer = loop {
        if let Some(found) = messages.iter().find(|m| m["id"] == 2) {
            break found.clone();
        }

        woken
            .recv_timeout(Duration::from_secs(60))
            .expect("the parse or a compile wakes the loop");
        messages = json
            .compiles_landed()
            .unwrap()
            .iter()
            .map(|m| serde_json::from_str(m).unwrap())
            .collect();
    };

    assert!(answer["result"].to_string().contains("second"), "{answer}");
}
