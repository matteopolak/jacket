//! The requests to fetch inlay hints and semantic tokens again go out once the check of an edit
//! has landed, not from every publication that finds it still on a worker: a client answers
//! them at once, and each answer would publish again and ask again while the check runs.
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use jai_language_server::{JsonSession, Limits};
use serde_json::{Value, json};
use test_support::lsp::{file_uri, lean_environment};

const INLAY_REFRESH: &str = "workspace/inlayHint/refresh";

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

/// How many of `messages` asked for inlay hints, each answered as a client does.
fn answer(json: &mut JsonSession, messages: &[Value]) -> usize {
    answer_counting(json, messages, INLAY_REFRESH)
}

/// Answers the refreshes in `messages` as a client does, and how many asked for `method`.
fn answer_counting(json: &mut JsonSession, messages: &[Value], method: &str) -> usize {
    let mut asked = 0;

    for message in messages.iter().filter(|m| m["id"].is_string()) {
        asked += usize::from(message["method"] == method);
        let again = send(
            json,
            &json!({"jsonrpc": "2.0", "id": message["id"], "result": null}),
        );

        asked += answer_counting(json, &again, method);
    }

    asked
}

/// The publication step until the check is in, as the server's loop runs it.
fn publish_until_landed(json: &mut JsonSession, landed: &Receiver<()>) -> usize {
    let mut asked = 0;

    // The document is parsed on a worker first.
    while json.parsing() {
        landed
            .recv_timeout(Duration::from_secs(60))
            .expect("the parse lands");
        let out = parse(json.compiles_landed().unwrap());

        asked += answer(json, &out);
    }

    for _ in 0..3 {
        let out = parse(json.flush_publications_unless_interrupted().unwrap());

        asked += answer(json, &out);
    }

    while json.compiles_waiting() {
        landed
            .recv_timeout(Duration::from_secs(60))
            .expect("the check lands");
        let out = parse(json.compiles_landed().unwrap());

        asked += answer(json, &out);
    }

    let out = parse(json.flush_publications_unless_interrupted().unwrap());

    asked + answer(json, &out)
}

#[test]
fn a_check_on_a_worker_is_asked_about_once_it_lands() {
    let mut json = JsonSession::with_environment(Limits::default(), lean_environment());
    let (wake, landed): (_, Receiver<()>) = channel();

    json.compile_on_workers(std::sync::Arc::new(move || {
        let _ = wake.send(());
    }));
    json.defer_publications(true);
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
    let uri = file_uri("/refresh_after/main.jai").as_str().to_string();
    let text = "f :: () -> int { return 1; }\nmain :: () { x := f(); }\n";

    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri, "languageId": "jai", "version": 1, "text": text}}}),
    );
    publish_until_landed(&mut json, &landed);
    // A new return type: the program is checked again on a worker.
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
            "textDocument": {"uri": uri, "version": 2},
            "contentChanges": [{"text": text.replace("int { return 1;", "float { return 1.5;")}]}}),
    );

    assert_eq!(publish_until_landed(&mut json, &landed), 1);
}

#[test]
fn a_pulling_client_is_asked_to_pull_again_once_the_check_lands() {
    let mut json = JsonSession::with_environment(Limits::default(), lean_environment());
    let (wake, landed): (_, Receiver<()>) = channel();

    json.compile_on_workers(std::sync::Arc::new(move || {
        let _ = wake.send(());
    }));
    json.defer_publications(true);
    json.defer_compiles(true);
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "capabilities": {
            "textDocument": {"diagnostic": {}},
            "workspace": {
                "diagnostics": {"refreshSupport": true},
                "inlayHint": {"refreshSupport": true},
            },
        }}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );
    let uri = file_uri("/pull_again/main.jai").as_str().to_string();
    let text = "f :: () -> int { return 1; }\nmain :: () { x := f(); }\n";

    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri, "languageId": "jai", "version": 1, "text": text}}}),
    );
    publish_until_landed(&mut json, &landed);
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
            "textDocument": {"uri": uri, "version": 2},
            "contentChanges": [{"text": text.replace("int { return 1;", "float { return 1.5;")}]}}),
    );
    // Hints asked for during the check are answered from the older one.
    let hints = send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 2, "method": "textDocument/diagnostic", "params": {
            "textDocument": {"uri": uri}}}),
    );

    let _ = hints;
    let (mut asked, mut inlay) = (0, 0);

    for _ in 0..4 {
        if json.parsing() || json.compiles_waiting() {
            landed.recv_timeout(Duration::from_secs(60)).unwrap();
            let out = parse(json.compiles_landed().unwrap());

            asked += answer_counting(&mut json, &out, "workspace/diagnostic/refresh");
            inlay += answer_counting(&mut json, &out, INLAY_REFRESH);
        }
    }

    assert_eq!((asked, inlay), (1, 1));
}
