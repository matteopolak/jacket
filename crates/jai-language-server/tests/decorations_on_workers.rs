//! With compiles on workers, a decoration request after an edit waits for the check of the text
//! as it is now instead of being answered from the last one: the editor keeps the hints it shows
//! until then and swaps them, never shown a stale type or a gap where the edit was. An edit
//! inside one body is checked again where the request is: its hints answer at once, before the
//! compile's spans move to the new text.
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

/// The answer to request `id`, once the compile it waits on has landed.
fn answer(json: &mut JsonSession, landed: &Receiver<()>, id: u64) -> Value {
    loop {
        landed
            .recv_timeout(Duration::from_secs(60))
            .expect("a compile lands");

        let messages = json.compiles_landed().unwrap();

        if let Some(found) = messages
            .iter()
            .map(|m| serde_json::from_str::<Value>(m).unwrap())
            .find(|m| m["id"] == id)
        {
            return found;
        }
    }
}

fn labels(reply: &Value) -> Vec<String> {
    reply["result"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["label"].as_str().unwrap_or_default().to_owned())
        .collect()
}

#[test]
fn an_inlay_hint_swaps_to_the_type_of_the_text_as_it_is_now() {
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
    let uri = file_uri("/hints/main.jai").as_str().to_string();
    let before = "f :: () -> int { return 1; }\nmain :: () { x := f(); }\n";
    let after = "f :: () -> bool { return true; }\nmain :: () { x := f(); }\n";
    let hints = |id: u64| {
        json!({"jsonrpc": "2.0", "id": id, "method": "textDocument/inlayHint", "params": {
            "textDocument": {"uri": uri}, "range": {
                "start": {"line": 0, "character": 0}, "end": {"line": 3, "character": 0}}}})
    };

    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri, "languageId": "jai", "version": 1, "text": before}}}),
    );
    assert!(send(&mut json, &hints(2)).iter().all(|m| m["id"] != 2));
    let first = labels(&answer(&mut json, &landed, 2));

    assert!(
        first.iter().any(|l| l.contains("int") || l.contains("s64")),
        "{first:?}"
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
            "textDocument": {"uri": uri, "version": 2}, "contentChanges": [{"text": after}]}}),
    );

    // Not answered from the check of the old text, whose type is wrong now: from the kept compile
    // with the declaration replaced in it, or from the compile that lands.
    let early = send(&mut json, &hints(3))
        .into_iter()
        .find(|m| m["id"] == 3);
    let second = labels(&early.unwrap_or_else(|| answer(&mut json, &landed, 3)));

    assert!(second.iter().any(|l| l.contains("bool")), "{second:?}");
    assert!(
        !second
            .iter()
            .any(|l| l.contains("int") || l.contains("s64")),
        "{second:?}"
    );
}

#[test]
fn an_edit_inside_a_body_answers_its_hints_at_once() {
    let mut json = JsonSession::new(Limits::default(), lean_environment());
    let (wake, landed) = channel();

    json.compile_on_workers(std::sync::Arc::new(move || {
        let _ = wake.send(());
    }));
    json.defer_compiles(true);
    // As the editor's loop does: the diagnostics wait for the edits to pause.
    json.defer_publications(true);
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"capabilities": {}}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );
    let uri = file_uri("/hints/main.jai").as_str().to_string();
    let before = "main :: () {\n    x := 1;\n    y := 2;\n}\n";
    let after = "main :: () {\n    x := 1.5;\n    y := 2;\n}\n";
    let hints = |id: u64| {
        json!({"jsonrpc": "2.0", "id": id, "method": "textDocument/inlayHint", "params": {
            "textDocument": {"uri": uri}, "range": {
                "start": {"line": 0, "character": 0}, "end": {"line": 4, "character": 0}}}})
    };

    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri, "languageId": "jai", "version": 1, "text": before}}}),
    );
    assert!(send(&mut json, &hints(2)).iter().all(|m| m["id"] != 2));
    let first = labels(&answer(&mut json, &landed, 2));

    assert!(
        first.iter().any(|l| l.contains("int") || l.contains("s64")),
        "{first:?}"
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
            "textDocument": {"uri": uri, "version": 2}, "contentChanges": [{"text": after}]}}),
    );

    // It waits for the document's parse only: no worker settles the compile first.
    assert!(send(&mut json, &hints(3)).iter().all(|m| m["id"] != 3));
    let started = std::time::Instant::now();
    let reply = loop {
        let messages = json.compiles_landed().unwrap();

        if let Some(found) = messages
            .iter()
            .map(|m| serde_json::from_str::<Value>(m).unwrap())
            .find(|m| m["id"] == 3)
        {
            break found;
        }

        assert!(!json.compiles_waiting(), "the hints waited for a worker");
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "the parse lands"
        );
        std::thread::sleep(Duration::from_millis(1));
    };
    let hinted: Vec<(u64, String)> = reply["result"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| {
            (
                h["position"]["line"].as_u64().unwrap(),
                h["label"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect();

    assert!(
        hinted
            .iter()
            .any(|(line, l)| *line == 1 && l.contains("float")),
        "{hinted:?}"
    );
    assert!(
        hinted
            .iter()
            .any(|(line, l)| *line == 2 && (l.contains("int") || l.contains("s64"))),
        "{hinted:?}"
    );
}
