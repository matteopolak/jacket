//! A panic on a compile worker is an error of what waited for it, as a panic where a message is
//! handled is: the server answers, and the next edit is checked as before.
// Only a debug build has the panic the tests ask for (`Jobs::debug_panic_next`).
#![cfg(debug_assertions)]
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use jai_language_server::{JsonSession, Limits};
use serde_json::{Value, json};
use test_support::lsp::{file_uri, lean_environment};

fn parsed(messages: Vec<String>) -> Vec<Value> {
    messages
        .iter()
        .map(|m| serde_json::from_str(m).unwrap())
        .collect()
}

fn send(json: &mut JsonSession, message: &Value) -> Vec<Value> {
    parsed(json.handle_json(&message.to_string()).unwrap())
}

/// The answer to request `id`, once a worker has said it is done.
fn answer(json: &mut JsonSession, landed: &Receiver<()>, id: u64) -> Value {
    loop {
        landed
            .recv_timeout(Duration::from_secs(60))
            .expect("a worker says it is done");

        let messages = parsed(json.compiles_landed().unwrap());

        if let Some(found) = messages.into_iter().find(|m| m["id"] == id) {
            return found;
        }
    }
}

#[test]
fn a_request_waiting_for_a_compile_that_panics_gets_an_error() {
    let mut json = JsonSession::new(Limits::default(), lean_environment());
    let (wake, landed) = channel();

    json.compile_on_workers(std::sync::Arc::new(move || {
        let _ = wake.send(());
    }));
    json.defer_compiles(true);
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"capabilities": {}}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );
    let uri = file_uri("/panic/main.jai").as_str().to_string();
    let text = "f :: () -> int { return 1; }\nmain :: () { x := f(); }\n";
    let hints = |id: u64| {
        json!({"jsonrpc": "2.0", "id": id, "method": "textDocument/inlayHint", "params": {
            "textDocument": {"uri": uri}, "range": {
                "start": {"line": 0, "character": 0}, "end": {"line": 3, "character": 0}}}})
    };

    json.debug_panic_in_next_background_job();
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri, "languageId": "jai", "version": 1, "text": text}}}),
    );
    assert!(send(&mut json, &hints(2)).iter().all(|m| m["id"] != 2));

    let failed = answer(&mut json, &landed, 2);

    assert_eq!(failed["error"]["code"], -32603, "{failed}");

    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
            "textDocument": {"uri": uri, "version": 2},
            "contentChanges": [{"text": text.replace("return 1", "return 2")}]}}),
    );
    let mut now = send(&mut json, &hints(3));

    now.retain(|m| m["id"] == 3);
    let now = now.pop().unwrap_or_else(|| answer(&mut json, &landed, 3));

    assert!(
        now["result"].as_array().is_some_and(|h| !h.is_empty()),
        "{now}"
    );
}
