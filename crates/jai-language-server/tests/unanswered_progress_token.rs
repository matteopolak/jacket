#![cfg(not(target_arch = "wasm32"))]
//! A client that is slow to answer `window/workDoneProgress/create` (Emacs's jsonrpc holds back
//! server requests that arrive in the same read as the reply it was waiting for) must not stop
//! the server from publishing diagnostics.
use std::time::Duration;

use serde_json::json;
use test_support::lsp::stdio::Server;
use test_support::lsp::{project, stdlib, uri_of};

#[test]
fn diagnostics_are_published_while_the_progress_token_is_unanswered() {
    let dir = project(
        "unanswered-token",
        &[
            ("jacket.toml", "[format]\n"),
            ("main.jai", "main :: () {\n    missing_name;\n}\n"),
        ],
    );
    let main = uri_of(&dir.join("main.jai"));
    let stdlib = stdlib();
    let server = Server::start_with_env(
        env!("CARGO_BIN_EXE_jailsp"),
        &[("JAIC_STDLIB", stdlib.as_os_str())],
    );

    server.leave_unanswered("window/workDoneProgress/create");
    let root = uri_of(dir.path());

    // Sent without waiting for the answer to `initialize`.
    server.send_request(
        "initialize",
        json!({"capabilities": {"window": {"workDoneProgress": true}},
            "workspaceFolders": [{"uri": root.as_str(), "name": "w"}]}),
    );
    server.notify("initialized", json!({}));
    server.open(main.as_str(), "main :: () {\n    missing_name;\n}\n");
    let mut asked_for_token = false;
    let published = loop {
        // Each message has the limit to itself.
        let message = server.wait_within(
            Duration::from_secs(60),
            "diagnostics while the progress token is unanswered",
            |_| true,
        );

        asked_for_token |= message["method"] == "window/workDoneProgress/create";

        if message["method"] == "textDocument/publishDiagnostics" {
            break message;
        }
    };

    assert!(
        asked_for_token,
        "the server never asked for a progress token"
    );
    assert!(
        published["params"]["diagnostics"]
            .as_array()
            .is_some_and(|d| !d.is_empty()),
        "{published}"
    );
}
