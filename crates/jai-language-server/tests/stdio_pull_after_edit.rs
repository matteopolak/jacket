#![cfg(not(target_arch = "wasm32"))]
//! The real server over stdio, driven as Neovim drives it: a diagnostics pull sent right after
//! an edit is answered, however the client's other requests and the server's refreshes
//! interleave with it.
use std::time::Duration;

use serde_json::{Value, json};
use test_support::lsp::stdio::{Server, result};
use test_support::lsp::{project, uri_of};

const TEXT: &str = "\
add :: (a: int, b: int) -> int {
    return a + b;
}

main :: () {
    total := add(1, 2);
    again := total;
}
";

/// The result of pull `id`. The client pulls the workspace again whenever it is asked to
/// meanwhile, as Neovim does.
fn pulled(server: &Server, id: i64) -> Value {
    result(
        server.wait_within(Duration::from_secs(60), "the pull's answer", |m| {
            if m["method"] == "workspace/diagnostic/refresh" {
                server.send_request(
                    "workspace/diagnostic",
                    json!({"identifier": "jai", "previousResultIds": []}),
                );
            }

            m["id"] == id && m.get("method").is_none()
        }),
    )
}

#[test]
fn a_pull_sent_right_after_an_edit_is_answered() {
    let dir = project(
        "stdio-pull",
        &[
            ("jacket.toml", "[project]\nentry = [\"main.jai\"]\n"),
            ("main.jai", TEXT),
        ],
    );
    let root = uri_of(dir.path());
    let uri = uri_of(&dir.path().join("main.jai")).as_str().to_string();
    let server = Server::start(env!("CARGO_BIN_EXE_jailsp"));

    server.initialize(json!({
        "workspaceFolders": [{"uri": root.as_str(), "name": "w"}],
        "capabilities": {
            "window": {"workDoneProgress": true},
            "textDocument": {"diagnostic": {}, "semanticTokens": {
                "requests": {"full": {"delta": true}, "range": true},
                "tokenTypes": [], "tokenModifiers": [], "formats": ["relative"]}},
            "workspace": {
                "diagnostics": {"refreshSupport": true},
                "inlayHint": {"refreshSupport": true},
                "semanticTokens": {"refreshSupport": true},
                "codeLens": {"refreshSupport": true}}}}));
    server.open(&uri, TEXT);

    let pull = || {
        let id = server.send_request(
            "textDocument/diagnostic",
            json!({"identifier": "jai", "textDocument": {"uri": uri}}),
        );

        server.send_request(
            "textDocument/semanticTokens/full",
            json!({"textDocument": {"uri": uri}}),
        );
        id
    };

    pulled(&server, pull());

    // Delete the `l` of `total` and pull at once, with the requests Neovim sends alongside.
    let edited = TEXT.replace("again := total;", "again := tota;");

    server.notify(
        "textDocument/didChange",
        json!({"textDocument": {"uri": uri, "version": 2}, "contentChanges": [{"text": edited}]}),
    );

    let answer = pulled(&server, pull());
    let items = answer["items"].as_array().unwrap();

    assert!(
        items.iter().any(|d| d["message"]
            .as_str()
            .unwrap()
            .contains("unknown identifier")),
        "{answer}"
    );
}
