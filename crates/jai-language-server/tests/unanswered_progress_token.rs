#![cfg(not(target_arch = "wasm32"))]
//! A client that is slow to answer `window/workDoneProgress/create` (Emacs's jsonrpc holds back
//! server requests that arrive in the same read as the reply it was waiting for) must not stop
//! the server from publishing diagnostics.
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
};

use jai_language_server::framing::{FrameDecoder, encode};
use serde_json::{Value, json};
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
    let mut child = Command::new(env!("CARGO_BIN_EXE_jailsp"))
        .env("JACKET_NO_UPDATE_CHECK", "1")
        .env("JAIC_STDLIB", stdlib())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let (sender, received) = mpsc::channel::<Value>();

    std::thread::spawn(move || {
        let mut decoder = FrameDecoder::new(16 << 20);
        let mut chunk = [0u8; 8192];

        while let Ok(count) = stdout.read(&mut chunk) {
            if count == 0 {
                return;
            }

            for message in decoder.push(&chunk[..count]).unwrap() {
                if sender
                    .send(serde_json::from_str(&message).unwrap())
                    .is_err()
                {
                    return;
                }
            }
        }
    });
    let root = uri_of(dir.path());

    for message in [
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "capabilities": {"window": {"workDoneProgress": true}},
            "workspaceFolders": [{"uri": root.as_str(), "name": "w"}]}}),
        json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
        json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {
            "uri": main.as_str(), "version": 1, "languageId": "jai",
            "text": "main :: () {\n    missing_name;\n}\n"}}}),
    ] {
        input.write_all(&encode(&message.to_string())).unwrap();
    }

    input.flush().unwrap();
    let mut asked_for_token = false;
    let mut seen = Vec::new();
    let published = loop {
        let message = received
            .recv_timeout(Duration::from_secs(60))
            .unwrap_or_else(|_| {
                panic!("no diagnostics while the progress token was unanswered: {seen:?}")
            });

        seen.push(message.to_string().chars().take(120).collect::<String>());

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
    drop(input);
    let _ = child.kill();
    let _ = child.wait();
}
