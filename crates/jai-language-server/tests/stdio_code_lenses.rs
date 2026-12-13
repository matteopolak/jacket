#![cfg(not(target_arch = "wasm32"))]
//! The real server over stdio: the polymorph and compile-time cost lenses of a freshly opened
//! file arrive once the program was compiled, though the first request found no summary yet.
use std::time::{Duration, Instant};

use serde_json::json;
use test_support::lsp::uri_of;

use super::stdio_undo_clears_error::Server;

const SOURCE: &str = "#import \"Basic\";\n\nidentity :: (x: $T) -> T { return x; }\n\nmain :: () {\n    a: u8 = 1;\n    print(\"%\\n\", identity(a));\n}\n\nslow_total :: (n: s64) -> s64 {\n    total := 0;\n    for 0..n - 1 total += it;\n    return total;\n}\n\nSLOW_TOTAL :: #run slow_total(2000000);\n";

#[test]
fn polymorph_and_cost_lenses_arrive_though_the_first_request_found_no_summary() {
    let dir = test_support::TempDir::new("jailsp-stdio-lenses");

    std::fs::write(dir.path().join("main.jai"), SOURCE).unwrap();
    let root = uri_of(dir.path());
    let uri = uri_of(&dir.path().join("main.jai"));
    let server = Server::start();

    server.send(
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "workspaceFolders": [{"uri": root.as_str(), "name": "w"}],
        "capabilities": {"workspace": {"codeLens": {"refreshSupport": true}}}}}),
    );
    server.until(30, |m| m["id"] == 1).expect("initialized");
    server.send(json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}));
    server.send(
        json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
        "textDocument": {"uri": uri.as_str(), "languageId": "jai", "version": 1, "text": SOURCE}}}),
    );

    let deadline = Instant::now() + Duration::from_secs(60);
    let mut titles: Vec<String> = Vec::new();
    let mut lines: Vec<u64> = Vec::new();

    for id in 11.. {
        if Instant::now() >= deadline {
            break;
        }

        server.send(
            json!({"jsonrpc": "2.0", "id": id, "method": "textDocument/codeLens",
            "params": {"textDocument": {"uri": uri.as_str()}}}),
        );

        if let Some(answer) = server.until(10, |m| m["id"].as_i64() == Some(id)) {
            lines = answer["result"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|l| l["range"]["start"]["line"].as_u64())
                .collect();
            titles = answer["result"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|l| l["command"]["title"].as_str().map(str::to_owned))
                .collect();

            // The `#run` is on the last line; its lens says what the evaluation cost.
            let costly = lines.contains(&(SOURCE.lines().count() as u64 - 1));

            if costly && titles.iter().any(|t| t.starts_with("1 polymorph: ")) {
                return;
            }
        }

        std::thread::sleep(Duration::from_millis(200));
    }

    panic!("lenses missing: {titles:?} at {lines:?}");
}
