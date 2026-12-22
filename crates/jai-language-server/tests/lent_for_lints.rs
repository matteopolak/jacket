//! While a program's check is lent to a worker for its lints, a request for the same text waits
//! for it to come back: it neither stops the lints nor compiles the program again. Taking it back
//! is for an edit, which the lints would only make for the old text.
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

fn parse(messages: Vec<String>) -> Vec<Value> {
    messages
        .iter()
        .map(|m| serde_json::from_str(m).unwrap())
        .collect()
}

#[test]
fn a_request_for_the_same_text_waits_for_the_lints() {
    let mut json = JsonSession::new(Limits::default(), lean_environment());
    let (wake, landed): (_, Receiver<()>) = channel();

    json.compile_on_workers(std::sync::Arc::new(move || {
        let _ = wake.send(());
    }));
    json.defer_compiles(true);
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "capabilities": {"textDocument": {"diagnostic": {}}}}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );
    let uri = file_uri("/lent/main.jai").as_str().to_string();
    let text = "f :: () -> int { return 1; }\nmain :: () { x := f(); }\n";

    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri, "languageId": "jai", "version": 1, "text": text}}}),
    );
    // A hover answered without a compile leaves one to make, as the editor's loop then does.
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 2, "method": "textDocument/hover", "params": {
            "textDocument": {"uri": uri}, "position": {"line": 1, "character": 13}}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 3, "method": "textDocument/diagnostic", "params": {
            "textDocument": {"uri": uri}}}),
    );
    let mut answered = parse(json.warm_pending().unwrap())
        .iter()
        .any(|m| m["id"] == 3);

    for _ in 0..20 {
        if answered {
            break;
        }

        landed
            .recv_timeout(Duration::from_secs(60))
            .expect("a compile or the lints land");
        let mut messages = parse(json.compiles_landed().unwrap());

        messages.extend(parse(json.warm_pending().unwrap()));

        answered = messages.iter().any(|m| m["id"] == 3);
    }

    assert!(answered, "the diagnostics never came");
    let stats = send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 4, "method": "jai/stats", "params": {}}),
    );

    assert_eq!(stats[0]["result"]["compiles"], 1, "{stats:?}");
}

/// The fields of a struct literal come from a compile of the text with a placeholder. The
/// completion makes it itself: with the check lent for its lints, and with no step of the
/// editor's loop between its arrival and its answer but taking back what the workers finish.
/// A placeholder left for a later request would be gone by then, as the lints put the compile
/// back to the document's text.
#[test]
fn a_struct_literal_completion_needs_no_background_step() {
    let mut json = JsonSession::new(Limits::default(), lean_environment());
    let (wake, landed): (_, Receiver<()>) = channel();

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
    let uri = file_uri("/lent/literal.jai").as_str().to_string();
    let text = "Dog :: struct { name: string; good: bool; }\n\
                main :: () {\n    dog := Dog.{ name = \"Rex\" };\n}\n";

    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri, "languageId": "jai", "version": 1, "text": text}}}),
    );
    json.flush_publications().unwrap();

    while json.background_waits_for_workers() {
        landed
            .recv_timeout(Duration::from_secs(60))
            .expect("the first check lands");
        json.compiles_landed().unwrap();
    }

    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
            "textDocument": {"uri": uri, "version": 2},
            "contentChanges": [{"text": text.replace("\"Rex\"", "\"Rex\", ")}]}}),
    );
    // Publishing lends the check for the document's lints.
    json.flush_publications().unwrap();
    let mut messages = send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 2, "method": "textDocument/completion", "params": {
            "textDocument": {"uri": uri}, "position": {"line": 2, "character": 31},
            "context": {"triggerKind": 1}}}),
    );

    while !messages.iter().any(|m| m["id"] == 2) {
        landed
            .recv_timeout(Duration::from_secs(60))
            .expect("the compile the completion waits for lands");
        messages = parse(json.compiles_landed().unwrap());
    }

    let answer = messages.iter().find(|m| m["id"] == 2).unwrap();

    assert!(
        answer["result"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["label"] == "good"),
        "{answer}"
    );
}
