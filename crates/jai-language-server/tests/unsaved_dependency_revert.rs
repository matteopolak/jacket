#![cfg(not(target_arch = "wasm32"))]
//! The real server over stdio: an unsaved change to a file that another one loads shows in that
//! one's hints and errors, and putting the text back takes it out again.
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use jai_language_server::framing::{FrameDecoder, encode};
use serde_json::{Value, json};
use test_support::lsp::{project, uri_of};

const LIB: &str = "value :: () -> int {\n    return 1;\n}\n";
const LIB_STRING: &str = "value :: () -> string {\n    return \"a\";\n}\n";

const MAIN: &str =
    "#load \"lib.jai\";\n\nmain :: () {\n    got := value();\n    n: int = value();\n}\n";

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

impl Server {
    /// Asks `method` and waits for its answer.
    fn ask(&self, id: u64, method: &str, params: Value) -> Value {
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));

        self.until(60, |m| m["id"] == id && m.get("method").is_none())
            .unwrap_or_else(|| panic!("{method} was never answered"))["result"]
            .clone()
    }

    /// The inlay hints and the errors of `uri`, fetched as a client does after a refresh.
    fn view(&self, next: &mut u64, uri: &str) -> (String, Vec<String>) {
        *next += 1;
        let hints = self.ask(
            *next,
            "textDocument/inlayHint",
            json!({"textDocument": {"uri": uri},
                "range": {"start": {"line": 0, "character": 0}, "end": {"line": 20, "character": 0}}}),
        );

        *next += 1;
        let report = self.ask(
            *next,
            "workspace/diagnostic",
            json!({"identifier": "jai", "previousResultIds": []}),
        );
        let errors = report["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| item["uri"] == uri)
            .flat_map(|item| item["items"].as_array().cloned().unwrap_or_default())
            .filter(|d| d["severity"] == 1)
            .map(|d| d["message"].as_str().unwrap().to_string())
            .collect();

        (hints.to_string(), errors)
    }

    /// Looks at `uri` until `done` accepts what it shows, for at most 30 seconds.
    fn wait_for(
        &self,
        next: &mut u64,
        uri: &str,
        what: &str,
        done: impl Fn(&str, &[String]) -> bool,
    ) {
        let deadline = Instant::now() + Duration::from_secs(30);

        loop {
            let (hints, errors) = self.view(next, uri);

            if done(&hints, &errors) {
                return;
            }

            assert!(Instant::now() < deadline, "{what}: {hints} {errors:?}");
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn change(&self, uri: &str, version: u32, text: &str) {
        self.send(
            json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
            "textDocument": {"uri": uri, "version": version}, "contentChanges": [{"text": text}]}}),
        );
    }
}

#[test]
fn putting_back_an_unsaved_change_takes_it_out_of_the_files_that_load_it() {
    let dir = project(
        "stdio-revert",
        &[
            ("jacket.toml", "[project]\nentry = [\"main.jai\"]\n"),
            ("lib.jai", LIB),
            ("main.jai", MAIN),
        ],
    );
    let root = uri_of(dir.path());
    let lib = uri_of(&dir.path().join("lib.jai")).as_str().to_string();
    let main = uri_of(&dir.path().join("main.jai")).as_str().to_string();
    let server = Server::start();
    let mut next = 100;

    server.send(
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "workspaceFolders": [{"uri": root.as_str(), "name": "w"}],
        "capabilities": {"textDocument": {"diagnostic": {}}}}}),
    );
    server.send(json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}));

    for (uri, text) in [(&lib, LIB), (&main, MAIN)] {
        server.send(
            json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri, "languageId": "jai", "version": 1, "text": text}}}),
        );
    }

    server.wait_for(&mut next, &main, "the int hint", |hints, errors| {
        hints.contains("s64") && errors.is_empty()
    });

    server.change(&lib, 2, LIB_STRING);
    server.wait_for(
        &mut next,
        &main,
        "the string hint and the type error",
        |hints, errors| hints.contains("string") && !errors.is_empty(),
    );

    server.change(&lib, 3, LIB);
    server.wait_for(
        &mut next,
        &main,
        "the int hint back and no error",
        |hints, errors| !hints.contains("string") && hints.contains("s64") && errors.is_empty(),
    );
}
