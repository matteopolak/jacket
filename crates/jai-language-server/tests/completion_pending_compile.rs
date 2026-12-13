//! Completion is never empty only because a compile is in flight: it answers from the last
//! compile, or waits for the pending one.
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use jai_language_server::{JsonSession, Limits, Position, Session, TextChange};
use serde_json::json;
use test_support::lsp::{file_uri, lean_environment, lean_session};

const SOURCE: &str =
    "Point :: struct {\n    x: int;\n    y: int;\n}\nmain :: () {\n    p: Point;\n    p.\n}\n";

fn at(line: u32, character: u32) -> Position {
    Position {
        line,
        character,
    }
}

fn labels(session: &Session, uri: &jai_language_server::DocumentUri) -> (Vec<String>, bool) {
    let list = session.completion(uri, at(6, 6)).unwrap();

    (
        list.items.into_iter().map(|i| i.label).collect(),
        list.is_incomplete,
    )
}

#[test]
fn a_member_list_asked_before_any_compile_ran_waits_for_it() {
    let mut session = lean_session();
    let uri = file_uri("/pending/first.jai");

    session.defer_compiles(true);
    session.open(uri.clone(), 1, SOURCE.into()).unwrap();
    let (found, incomplete) = labels(&session, &uri);

    assert!(found.contains(&"x".to_string()), "{found:?} {incomplete}");
}

#[test]
fn a_member_list_asked_right_after_an_edit_comes_from_the_last_compile() {
    let mut session = lean_session();
    let uri = file_uri("/pending/edited.jai");

    session.defer_compiles(true);
    session
        .open(uri.clone(), 1, SOURCE.replace("    p.\n", "    p.x;\n"))
        .unwrap();
    session.publications();
    let edit = TextChange {
        range: None,
        range_length: None,
        text: SOURCE.into(),
    };

    session.change(&uri, 2, &[edit]).unwrap();
    let (found, incomplete) = labels(&session, &uri);

    assert!(found.contains(&"x".to_string()), "{found:?} {incomplete}");
}

#[test]
fn a_member_list_asked_while_the_first_compile_is_on_a_worker_waits_for_it() {
    let mut json = JsonSession::with_environment(Limits::default(), lean_environment());
    let (wake, landed): (_, Receiver<()>) = channel();

    json.compile_on_workers(Arc::new(move || {
        let _ = wake.send(());
    }));
    json.defer_compiles(true);
    let send = |json: &mut JsonSession, message: serde_json::Value| -> Vec<serde_json::Value> {
        json.handle_json(&message.to_string())
            .unwrap()
            .iter()
            .map(|m| serde_json::from_str(m).unwrap())
            .collect()
    };
    let uri = file_uri("/pending/workers.jai").as_str().to_string();

    send(
        &mut json,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"capabilities": {}}}),
    );
    send(
        &mut json,
        json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );
    send(
        &mut json,
        json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri, "languageId": "jai", "version": 1, "text": SOURCE}}}),
    );

    // The document is parsed on a worker first.
    for _ in 0..100 {
        if !json.parsing() {
            break;
        }

        landed
            .recv_timeout(Duration::from_secs(60))
            .expect("the parse lands");
        json.compiles_landed().unwrap();
    }

    // A hover answered without a compile leaves one to make, as the editor's loop then does.
    send(
        &mut json,
        json!({"jsonrpc": "2.0", "id": 3, "method": "textDocument/hover", "params": {
            "textDocument": {"uri": uri}, "position": {"line": 4, "character": 1}}}),
    );
    let _ = json.warm_pending();

    let answers = send(
        &mut json,
        json!({"jsonrpc": "2.0", "id": 2, "method": "textDocument/completion", "params": {
            "textDocument": {"uri": uri}, "position": {"line": 6, "character": 6}}}),
    );
    let reply = answers
        .iter()
        .find(|m| m["id"] == 2)
        .unwrap_or_else(|| panic!("{answers:?}"));
    let items = reply["result"]["items"]
        .as_array()
        .cloned()
        .unwrap_or_default();

    assert!(items.iter().any(|i| i["label"] == "x"), "{reply}");
}
