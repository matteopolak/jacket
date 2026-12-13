//! A lens request that finds no polymorph summary leaves one to make, and it stays queued while
//! a worker still has the compile it needs: the lenses then arrive once the compile lands.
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

fn lens_titles(json: &mut JsonSession, uri: &str, id: u64) -> Vec<String> {
    let answer = send(
        json,
        &json!({"jsonrpc": "2.0", "id": id, "method": "textDocument/codeLens", "params": {
            "textDocument": {"uri": uri}}}),
    );

    answer
        .iter()
        .filter(|m| m["id"] == id)
        .flat_map(|m| m["result"].as_array().cloned().unwrap_or_default())
        .filter_map(|l| l["command"]["title"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn the_summary_a_request_left_waits_for_the_compile_a_worker_has() {
    let mut json = JsonSession::with_environment(Limits::default(), lean_environment());
    let (wake, landed): (_, Receiver<()>) = channel();

    json.compile_on_workers(std::sync::Arc::new(move || {
        let _ = wake.send(());
    }));
    json.defer_compiles(true);
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "capabilities": {"workspace": {"codeLens": {"refreshSupport": true}}}}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );
    let uri = file_uri("/poly/main.jai").as_str().to_string();
    let text =
        "identity :: (x: $T) -> T { return x; }\nmain :: () { a: u8 = 1; b := identity(a); }\n";

    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri, "languageId": "jai", "version": 1, "text": text}}}),
    );

    // Requests do not compile: the summary is left for the loop's background work.
    let first = lens_titles(&mut json, &uri, 2);

    assert!(!first.iter().any(|t| t.contains("polymorph")), "{first:?}");
    assert!(
        json.polymorphs_waiting(),
        "the request left nothing to summarize"
    );

    // The compile it needs is handed to a worker, which has not landed: the summary is not
    // made, and it must stay queued for when the worker is done.
    json.background_work().unwrap();
    assert!(
        json.polymorphs_waiting(),
        "the summary was dropped while the compile was still made"
    );

    let mut titles = Vec::new();

    for id in 3..40 {
        if landed.recv_timeout(Duration::from_secs(60)).is_err() {
            break;
        }

        json.compiles_landed().unwrap();
        json.background_work().unwrap();
        titles = lens_titles(&mut json, &uri, id);

        if titles.iter().any(|t| t.starts_with("1 polymorph: ")) {
            return;
        }
    }

    panic!("the polymorph lens never arrived: {titles:?}");
}
