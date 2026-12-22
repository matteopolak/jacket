#![cfg(not(target_arch = "wasm32"))]
//! The real server over stdio, driven as an editor that pulls diagnostics drives it: an edit
//! that is undone leaves no error behind, however soon after it the undo comes.
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use jai_language_server::framing::{FrameDecoder, encode};
use serde_json::{Value, json};
use test_support::lsp::uri_of;


pub(crate) struct Server {
    child: std::process::Child,
    input: Arc<Mutex<std::process::ChildStdin>>,
    messages: Receiver<Value>,
    /// The result id of the last diagnostics pull's answer, sent back with the next pull.
    last_result: Mutex<Option<String>>,
}

impl Server {
    pub(crate) fn start() -> Server {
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
            last_result: Mutex::new(None),
        }
    }

    pub(crate) fn send(&self, message: Value) {
        write(&self.input, &message);
    }

    /// The first message `done` accepts, however long the server takes: for a test of what the
    /// server does rather than when, on a machine whose other work goes first (indexing runs
    /// at a lower priority). `None` once the server is gone.
    pub(crate) fn wait_for(&self, mut done: impl FnMut(&Value) -> bool) -> Option<Value> {
        std::iter::from_fn(|| self.messages.recv().ok()).find(|message| done(message))
    }

    /// Reads until `done` accepts a message, for at most `seconds`.
    pub(crate) fn until(
        &self,
        seconds: u64,
        mut done: impl FnMut(&Value) -> bool,
    ) -> Option<Value> {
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


const CLEAN: &str = "give :: () -> int {\n    value := 1;\n    value += 1;\n    return value;\n}\n";
const BROKEN: &str = "give :: () -> int {\n    value := 1;\n    value += 1;\n    return valu;\n}\n";

/// Pulls the document's diagnostics the way an editor does: when the server asks for a refresh
/// and every so often, until `done` accepts the errors shown or `seconds` pass. The last errors
/// seen are returned.
fn pulled_until(
    server: &Server,
    uri: &str,
    next: &mut i64,
    seconds: u64,
    done: impl Fn(&[String]) -> bool,
) -> Vec<String> {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    let mut shown: Vec<String> = Vec::new();

    for _ in 0.. {
        if Instant::now() >= deadline {
            break;
        }

        *next += 1;
        let id = *next;

        server.send(
            json!({"jsonrpc": "2.0", "id": id, "method": "textDocument/diagnostic",
            "params": {"identifier": "jai", "textDocument": {"uri": uri},
            "previousResultId": *server.last_result.lock().unwrap()}}),
        );

        let Some(answer) = server.until(5, |m| m["id"].as_i64() == Some(id)) else {
            continue;
        };

        *server.last_result.lock().unwrap() =
            answer["result"]["resultId"].as_str().map(str::to_owned);
        shown = answer["result"]["items"]
            .as_array()
            .map_or_default(|items| {
                items
                    .iter()
                    .filter(|d| d["severity"] == 1)
                    .map(|d| d["message"].as_str().unwrap_or_default().to_string())
                    .collect()
            });

        if done(&shown) {
            return shown;
        }

        std::thread::sleep(Duration::from_millis(100));
    }

    shown
}

/// The errors a workspace pull lists for `uri` at `version`, once it lists them for it.
fn workspace_errors(server: &Server, uri: &str, next: &mut i64, version: i32) -> Vec<String> {
    *next += 1;
    let id = *next;

    server.send(
        json!({"jsonrpc": "2.0", "id": id, "method": "workspace/diagnostic",
        "params": {"identifier": "jai", "previousResultIds": []}}),
    );
    let answer = server
        .until(30, |m| m["id"].as_i64() == Some(id))
        .expect("the workspace pull was answered");

    answer["result"]["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["uri"] == uri && item["version"] == version)
        .flat_map(|item| item["items"].as_array().cloned().unwrap_or_default())
        .filter(|d| d["severity"] == 1)
        .map(|d| d["message"].as_str().unwrap_or_default().to_string())
        .collect()
}

/// The edit an editor sends for typing: the letter `e` at the end of `return value` is deleted
/// (`BROKEN`) or put back (`CLEAN`).
fn copy_all(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();

    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());

        if entry.file_type().unwrap().is_dir() {
            copy_all(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn change(server: &Server, uri: &str, version: i32, text: &str) {
    let (start, end, inserted) = if text == BROKEN {
        (15, 16, "")
    } else {
        (15, 15, "e")
    };

    server.send(
        json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
        "textDocument": {"uri": uri, "version": version}, "contentChanges": [{
            "range": {"start": {"line": 3, "character": start}, "end": {"line": 3, "character": end}},
            "text": inserted}]}}),
    );

    // What an editor asks of the server after each keystroke.
    let document = json!({"uri": uri});
    let range = json!({"start": {"line": 0, "character": 0}, "end": {"line": 9, "character": 0}});

    for (n, (method, params)) in [
        (
            "textDocument/semanticTokens/full",
            json!({"textDocument": document}),
        ),
        (
            "textDocument/inlayHint",
            json!({"textDocument": document, "range": range}),
        ),
        (
            "textDocument/documentSymbol",
            json!({"textDocument": document}),
        ),
        ("textDocument/codeLens", json!({"textDocument": document})),
        (
            "textDocument/foldingRange",
            json!({"textDocument": document}),
        ),
        (
            "textDocument/codeAction",
            json!({"textDocument": document, "range": range, "context": {"diagnostics": []}}),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        server.send(
            json!({"jsonrpc": "2.0", "id": 1000 + i64::from(version) * 10 + n as i64,
            "method": method, "params": params}),
        );
    }
}

fn undone_after(pauses: &[Duration]) {
    let dir = test_support::TempDir::new("jailsp-stdio-undo");
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../editors/vscode/test/e2e/fixture");

    copy_all(&fixture, dir.path());
    let root = uri_of(dir.path());
    let uri = uri_of(&dir.path().join("live_lib.jai"))
        .as_str()
        .to_string();
    let server = Server::start();
    let mut next = 100;

    server.send(
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "workspaceFolders": [{"uri": root.as_str(), "name": "w"}],
        "capabilities": {
            "textDocument": {"diagnostic": {}},
            "workspace": {"diagnostics": {"refreshSupport": true}}}}}),
    );
    server.send(json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}));
    server.send(
        json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
        "textDocument": {"uri": uri, "languageId": "jai", "version": 1, "text": CLEAN}}}),
    );
    let clean = pulled_until(&server, &uri, &mut next, 60, <[String]>::is_empty);

    assert!(clean.is_empty(), "{clean:?}");
    let mut version = 1;

    for pause in pauses {
        version += 1;
        change(&server, &uri, version, BROKEN);

        if *pause > Duration::from_millis(100) {
            let broken = pulled_until(&server, &uri, &mut next, 30, |errors| !errors.is_empty());

            assert!(!broken.is_empty(), "the error was never shown");
        } else {
            std::thread::sleep(*pause);
        }

        version += 1;
        change(&server, &uri, version, CLEAN);
        let left = pulled_until(&server, &uri, &mut next, 30, <[String]>::is_empty);

        assert!(left.is_empty(), "the error stayed after the undo: {left:?}");
    }

    let listed = workspace_errors(&server, &uri, &mut next, version);

    assert!(listed.is_empty(), "the workspace lists {listed:?}");
}

#[test]
fn an_undo_after_the_error_was_shown_clears_it() {
    undone_after(&[Duration::from_secs(2)]);
}

#[test]
fn an_undo_before_the_error_was_shown_clears_it() {
    undone_after(&[Duration::from_millis(50)]);
}

#[test]
fn an_undo_of_a_state_already_checked_clears_it() {
    undone_after(&[
        Duration::from_secs(2),
        Duration::from_millis(50),
        Duration::from_millis(50),
    ]);
}

#[test]
fn undos_at_any_pace_clear_the_error() {
    let pauses: Vec<Duration> = [
        0, 1, 3, 8, 20, 50, 90, 150, 220, 300, 450, 700, 0, 5, 40, 120,
    ]
    .into_iter()
    .map(Duration::from_millis)
    .collect();

    undone_after(&pauses);
}
