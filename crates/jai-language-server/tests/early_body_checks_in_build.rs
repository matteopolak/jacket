#![cfg(not(target_arch = "wasm32"))]
//! The real server over stdio: a build metaprogram that reads `TYPECHECKED` messages gets the
//! bodies of the program's sources checked before it adds the rest of the program. A body that
//! needs a constant or module argument it adds later fails that early check; the editor must not
//! show that failure once the name is there.
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use jai_language_server::framing::{FrameDecoder, encode};
use serde_json::{Value, json};
use test_support::lsp::{project, uri_of};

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
    fn ask(&self, id: u64, method: &str, params: Value) -> Value {
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        self.until(120, |m| m["id"] == id && m.get("method").is_none())
            .unwrap_or_else(|| panic!("{method} was never answered"))["result"]
            .clone()
    }
}

const FIRST: &str = r#"#import "Basic";
#import "Compiler";
#run build();
build :: () {
    set_build_options_dc(.{do_output = false});
    w := compiler_create_workspace("app");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_file("main.jai", w);
    add_build_string("LATE :: 3; DEBUG :: false;", w);
    while true {
        message := compiler_wait_for_message();
        if message.workspace != w continue;
        if message.kind == {
            case .TYPECHECKED;
                typechecked := cast(*Message_Typechecked) message;
                for typechecked.structs {
                    s := it.expression.defined_type;
                }
            case .COMPLETE;
                break;
        }
    }
    compiler_end_intercept(w);
}
"#;

const MAIN: &str = r#"using Basic :: #import "Basic"()(MEMORY_DEBUGGER = DEBUG);
#import "Bucket_Array";
Data :: struct { info: Holder.Info; flags: Holder.Flag; }
Holder :: struct {
    using #as data: Data;
    values: [4] s32;
    Info :: struct { size: s64; }
    Flag :: enum { A; B; }
}
all: Bucket_Array(Holder, 8);
touch :: (data: Data) -> s64 { return data.info.size; }
visit :: () {
    for * holder : all {
        holder.values[0] = 1;
        assert(touch(holder.*) >= 0);
        #if DEBUG { print("%\n", it_index); }
    }
}
total :: (holder: Holder) -> s32 {
    sum: s32;
    for holder.values { sum += it + LATE; }
    assert(sum >= 0);
    return sum;
}
main :: () {
    holder: Holder;
    print("%\n", total(holder));
}
"#;


#[test]
fn a_body_that_needs_a_name_added_later_shows_no_error_once_it_is_there() {
    let dir = project(
        "early-body-checks-stdio",
        &[
            ("first.jai", FIRST),
            ("main.jai", MAIN),
            ("jacket.toml", "[project]\nentry = [\"first.jai\"]\n"),
        ],
    );
    let root = dir.to_path_buf();
    let server = Server::start();
    let mut id = 1u64;
    let ru = uri_of(&root).as_str().to_string();

    server.ask(id, "initialize", json!({"processId": null, "rootUri": ru, "workspaceFolders": [{"uri": ru, "name": "app"}],
        "capabilities": {"textDocument": {"diagnostic": {"dynamicRegistration": false}}, "workspace": {"diagnostics": {"refreshSupport": true}}}}));
    server.send(json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}));
    let mut uris = Vec::new();

    for file in ["first.jai", "main.jai"] {
        let uri = uri_of(&root.join(file)).as_str().to_string();
        let text = std::fs::read_to_string(root.join(file)).unwrap();

        server.send(
            json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri, "languageId": "jai", "version": 1, "text": text}}}),
        );
        uris.push(uri);
    }

    // The editor pulls again whenever the server says its answers moved.
    let mut errors = Vec::new();

    for _ in 0..8 {
        errors.clear();

        for uri in &uris {
            id += 1;
            let report = server.ask(
                id,
                "textDocument/diagnostic",
                json!({"textDocument": {"uri": uri}}),
            );

            for item in report["items"].as_array().cloned().unwrap_or_default() {
                if item["severity"] == 1 {
                    errors.push(item["message"].as_str().unwrap_or_default().to_string());
                }
            }
        }

        if server
            .until(20, |m| m["method"] == "workspace/diagnostic/refresh")
            .is_none()
        {
            break;
        }
    }

    assert_eq!(errors, Vec::<String>::new());
}
