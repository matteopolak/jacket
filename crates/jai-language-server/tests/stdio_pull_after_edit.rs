#![cfg(not(target_arch = "wasm32"))]
//! The real server over stdio, driven as Neovim drives it: a diagnostics pull sent right after
//! an edit is answered, however the client's other requests and the server's refreshes
//! interleave with it.
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use jai_language_server::framing::{FrameDecoder, encode};
use serde_json::{Value, json};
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

struct Server {
    child: std::process::Child,
    input: Arc<Mutex<std::process::ChildStdin>>,
    messages: Receiver<Value>,
}

impl Server {
    fn start() -> Server {
        let mut child = Command::new(env!("CARGO_BIN_EXE_jailsp"))
            .env("JACKET_NO_UPDATE_CHECK", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let input = Arc::new(Mutex::new(child.stdin.take().unwrap()));
        let mut stdout = child.stdout.take().unwrap();
        let (sender, messages) = channel();
        let answers = Arc::clone(&input);

        // Reads what the server sends, answering its requests with `null` as a client does.
        std::thread::spawn(move || {
            let mut decoder = FrameDecoder::new(16 * 1024 * 1024);
            let mut chunk = [0u8; 8192];

            loop {
                let count = stdout.read(&mut chunk).unwrap_or(0);

                if count == 0 {
                    return;
                }

                for text in decoder.push(&chunk[..count]).unwrap() {
                    let message: Value = serde_json::from_str(&text).unwrap();

                    if message["method"].is_string() && !message["id"].is_null() {
                        write(
                            &answers,
                            &json!({"jsonrpc": "2.0", "id": message["id"], "result": null}),
                        );
                    }

                    if sender.send(message).is_err() {
                        return;
                    }
                }
            }
        });

        Server {
            child,
            input,
            messages,
        }
    }

    fn send(&self, message: Value) {
        write(&self.input, &message);
    }

    /// Reads until `done` accepts a message, for at most `seconds`.
    fn until(&self, seconds: u64, mut done: impl FnMut(&Value) -> bool) -> Option<Value> {
        let deadline = Instant::now() + Duration::from_secs(seconds);

        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let message = self.messages.recv_timeout(left).ok()?;

            if done(&message) {
                return Some(message);
            }
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn write(input: &Mutex<std::process::ChildStdin>, message: &Value) {
    let mut input = input.lock().unwrap();

    input.write_all(&encode(&message.to_string())).unwrap();
    input.flush().unwrap();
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
    let server = Server::start();

    server.send(
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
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
                "codeLens": {"refreshSupport": true}}}}}),
    );
    server.send(json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}));
    server.send(
        json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
        "textDocument": {"uri": uri, "languageId": "jai", "version": 1, "text": TEXT}}}),
    );
    server.send(
        json!({"jsonrpc": "2.0", "id": 2, "method": "textDocument/diagnostic",
        "params": {"identifier": "jai", "textDocument": {"uri": uri}}}),
    );
    server.send(
        json!({"jsonrpc": "2.0", "id": 3, "method": "textDocument/semanticTokens/full",
        "params": {"textDocument": {"uri": uri}}}),
    );

    // The client pulls the workspace again whenever it is asked to, as Neovim does.
    let mut next = 10;
    let first = server.until(60, |m| {
        if m["method"] == "workspace/diagnostic/refresh" {
            next += 1;
            server.send(
                json!({"jsonrpc": "2.0", "id": next, "method": "workspace/diagnostic",
                "params": {"identifier": "jai", "previousResultIds": []}}),
            );
        }

        m["id"] == 2
    });

    assert!(first.is_some(), "the first pull was never answered");

    // Delete the `l` of `total` and pull at once, with the requests Neovim sends alongside.
    let edited = TEXT.replace("again := total;", "again := tota;");

    server.send(
        json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
        "textDocument": {"uri": uri, "version": 2}, "contentChanges": [{"text": edited}]}}),
    );
    server.send(
        json!({"jsonrpc": "2.0", "id": 4, "method": "textDocument/diagnostic",
        "params": {"identifier": "jai", "textDocument": {"uri": uri}}}),
    );
    server.send(
        json!({"jsonrpc": "2.0", "id": 5, "method": "textDocument/semanticTokens/full",
        "params": {"textDocument": {"uri": uri}}}),
    );

    let answer = server
        .until(60, |m| {
            if m["method"] == "workspace/diagnostic/refresh" {
                next += 1;
                server.send(
                    json!({"jsonrpc": "2.0", "id": next, "method": "workspace/diagnostic",
                    "params": {"identifier": "jai", "previousResultIds": []}}),
                );
            }

            m["id"] == 4
        })
        .expect("the pull after the edit was never answered");
    let items = answer["result"]["items"].as_array().unwrap();

    assert!(
        items.iter().any(|d| d["message"]
            .as_str()
            .unwrap()
            .contains("unknown identifier")),
        "{answer}"
    );
}
