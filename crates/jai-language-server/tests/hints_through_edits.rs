//! A syntax error typed into a file leaves the type hints it had: the hints go straight from
//! the last good ones to those of the text that checks again, with no empty or partial answer
//! between.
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

/// Every message the session sends until request `id` is answered, with that answer in it.
fn until_answered(json: &mut JsonSession, landed: &Receiver<()>, id: u64) -> Vec<Value> {
    let mut seen = Vec::new();

    for _ in 0..20 {
        landed
            .recv_timeout(Duration::from_secs(60))
            .expect("a compile lands");
        let messages: Vec<Value> = json
            .compiles_landed()
            .unwrap()
            .iter()
            .map(|m| serde_json::from_str(m).unwrap())
            .collect();
        let done = messages.iter().any(|m| m["id"] == id);

        seen.extend(messages);

        if done {
            return seen;
        }
    }

    panic!("request {id} is never answered");
}

/// Everything sent for a request `id` for hints, whether at once or after a compile landed.
fn ask(json: &mut JsonSession, landed: &Receiver<()>, request: &Value) -> Vec<Value> {
    let id = request["id"].as_u64().unwrap();
    let mut out = send(json, request);

    if !out.iter().any(|m| m["id"] == id) {
        out.extend(until_answered(json, landed, id));
    }

    out
}

fn labels(messages: &[Value], id: u64) -> Vec<String> {
    let reply = messages.iter().find(|m| m["id"] == id).unwrap();

    reply["result"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["label"].as_str().unwrap_or_default().to_owned())
        .collect()
}

#[test]
fn a_hint_survives_a_syntax_error_and_swaps_once_the_text_checks() {
    let mut json = JsonSession::with_environment(Limits::default(), lean_environment());
    let (wake, landed) = channel();

    json.compile_on_workers(std::sync::Arc::new(move || {
        let _ = wake.send(());
    }));
    json.defer_compiles(true);
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "capabilities": {"workspace": {"inlayHint": {"refreshSupport": true}}}}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );
    let uri = file_uri("/hints_through/main.jai").as_str().to_string();
    let good = "main :: () {\n    n := 1;\n    m := n;\n    k := 2.5;\n}\n";
    let broken = "main :: () {\n    n := ;\n    m := n;\n    k := 2.5;\n}\n";
    let hints = |id: u64| {
        json!({"jsonrpc": "2.0", "id": id, "method": "textDocument/inlayHint", "params": {
            "textDocument": {"uri": uri}, "range": {
                "start": {"line": 0, "character": 0}, "end": {"line": 5, "character": 0}}}})
    };
    let change = |version: u64, text: &str| {
        json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
            "textDocument": {"uri": uri, "version": version}, "contentChanges": [{"text": text}]}})
    };

    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri, "languageId": "jai", "version": 1, "text": good}}}),
    );
    let first = labels(&ask(&mut json, &landed, &hints(2)), 2);

    assert_eq!(first.len(), 3, "{first:?}");

    send(&mut json, &change(2, broken));
    let during = labels(&ask(&mut json, &landed, &hints(3)), 3);

    // Every hint keeps its last good type while the text does not parse.
    assert_eq!(during, first);

    send(&mut json, &change(3, good));
    let back = ask(&mut json, &landed, &hints(4));

    assert_eq!(labels(&back, 4), first);
}
