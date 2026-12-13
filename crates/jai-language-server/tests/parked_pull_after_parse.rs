//! A diagnostics pull that arrives while the document is still being parsed is answered once
//! the parse is in, also when another message of the client took the parse in first.
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use jai_language_server::{JsonSession, Limits};
use serde_json::{Value, json};
use test_support::lsp::{file_uri, lean_environment};

fn send(json: &mut JsonSession, message: &Value) -> Vec<Value> {
    json.handle_json(&message.to_string())
        .unwrap()
        .iter()
        .map(|m| serde_json::from_str(m).unwrap())
        .collect()
}

/// What the idle loop of a transport sends until nothing is left on a worker.
fn settle(json: &mut JsonSession, landed: &Receiver<()>) -> Vec<Value> {
    let mut out = Vec::new();

    for _ in 0..20 {
        out.extend(
            json.compiles_landed()
                .unwrap()
                .iter()
                .map(|m| serde_json::from_str::<Value>(m).unwrap()),
        );

        if !json.parsing() && !json.compiles_waiting() {
            break;
        }

        let _ = landed.recv_timeout(Duration::from_millis(500));
    }

    out
}

#[test]
fn a_pull_parked_for_the_parse_is_answered_when_a_later_message_takes_the_parse_in() {
    let mut json = JsonSession::with_environment(Limits::default(), lean_environment());
    let (wake, landed): (_, Receiver<()>) = channel();

    json.compile_on_workers(std::sync::Arc::new(move || {
        let _ = wake.send(());
    }));
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "capabilities": {"textDocument": {"diagnostic": {}}}}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );
    let uri = file_uri("/parked/main.jai").as_str().to_string();

    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri, "languageId": "jai", "version": 1,
                "text": "main :: () { missing_name; }\n"}}}),
    );
    assert!(json.parsing(), "the parse is on a thread");
    let asked = send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 2, "method": "textDocument/diagnostic", "params": {
            "textDocument": {"uri": uri}}}),
    );

    assert!(asked.is_empty(), "parked until the parse is in");
    // Any message that reads the documents takes the parse in before the transport does.
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "workspace/didChangeConfiguration", "params": {
            "settings": {}}}),
    );
    let answers = settle(&mut json, &landed);
    let report = answers
        .iter()
        .find(|m| m["id"] == 2)
        .unwrap_or_else(|| panic!("the pull was never answered: {answers:?}"));

    assert!(
        report["result"]["items"]
            .as_array()
            .is_some_and(|items| !items.is_empty()),
        "{report}"
    );
}
