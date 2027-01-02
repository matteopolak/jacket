#![cfg(not(target_arch = "wasm32"))]
//! The real server over stdio: the polymorph and compile-time cost lenses of a freshly opened
//! file arrive once the program was compiled, though the first request found no summary yet.
use std::time::{Duration, Instant};

use serde_json::json;
use test_support::lsp::stdio::Server;
use test_support::lsp::uri_of;

const SOURCE: &str = "#import \"Basic\";\n\nidentity :: (x: $T) -> T { return x; }\n\nmain :: () {\n    a: u8 = 1;\n    print(\"%\\n\", identity(a));\n}\n\nslow_total :: (n: s64) -> s64 {\n    total := 0;\n    for 0..n - 1 total += it;\n    return total;\n}\n\nSLOW_TOTAL :: #run slow_total(2000000);\n";

#[test]
fn polymorph_and_cost_lenses_arrive_though_the_first_request_found_no_summary() {
    let dir = test_support::TempDir::new("jailsp-stdio-lenses");

    std::fs::write(dir.path().join("main.jai"), SOURCE).unwrap();
    let root = uri_of(dir.path());
    let uri = uri_of(&dir.path().join("main.jai"));
    let server = Server::start(env!("CARGO_BIN_EXE_jailsp"));

    server.initialize_within(
        Duration::from_secs(30),
        json!({
            "workspaceFolders": [{"uri": root.as_str(), "name": "w"}],
            "capabilities": {"workspace": {"codeLens": {"refreshSupport": true}}}}),
    );
    server.open(uri.as_str(), SOURCE);

    let deadline = Instant::now() + Duration::from_secs(60);
    let mut titles: Vec<String> = Vec::new();
    let mut lines: Vec<u64> = Vec::new();

    while Instant::now() < deadline {
        server.discard_received();
        let id = server.send_request(
            "textDocument/codeLens",
            json!({"textDocument": {"uri": uri.as_str()}}),
        );

        let Some(answer) = server.try_answer_within(Duration::from_secs(10), id) else {
            continue;
        };

        lines = answer
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|l| l["range"]["start"]["line"].as_u64())
            .collect();
        titles = answer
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

        // Asked again every so often, refresh or not.
        server.try_wait_within(Duration::from_millis(200), "a code lens refresh", |m| {
            m["method"] == "workspace/codeLens/refresh"
        });
    }

    panic!("lenses missing: {titles:?} at {lines:?}");
}
