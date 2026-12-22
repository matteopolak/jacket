//! Completion is never empty only because a compile is in flight: it answers from the last
//! compile, or waits for the pending one.
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use jai_language_server::{Environment, JsonSession, Limits, Position, Session, TextChange};
use jaic::sema::{FileSystem, VirtualFs};
use serde_json::json;
use test_support::lsp::{file_uri, lean_environment, lean_session};

const SOURCE: &str =
    "Point :: struct {\n    x: int;\n    y: int;\n}\nmain :: () {\n    p: Point;\n    p.\n}\n";

fn at(line: u32, character: u32) -> Position {
    Position {
        line,
        character,
    }
}

fn labels(session: &Session, uri: &jai_language_server::DocumentUri) -> (Vec<String>, bool) {
    let list = session.completion(uri, at(6, 6)).unwrap();

    (
        list.items.into_iter().map(|i| i.label).collect(),
        list.is_incomplete,
    )
}

#[test]
fn a_member_list_asked_before_any_compile_ran_waits_for_it() {
    let mut session = lean_session();
    let uri = file_uri("/pending/first.jai");

    session.defer_compiles(true);
    session.open(uri.clone(), 1, SOURCE.into()).unwrap();
    let (found, incomplete) = labels(&session, &uri);

    assert!(found.contains(&"x".to_string()), "{found:?} {incomplete}");
}

#[test]
fn a_member_list_asked_right_after_an_edit_comes_from_the_last_compile() {
    let mut session = lean_session();
    let uri = file_uri("/pending/edited.jai");

    session.defer_compiles(true);
    session
        .open(uri.clone(), 1, SOURCE.replace("    p.\n", "    p.x;\n"))
        .unwrap();
    session.publications();
    let edit = TextChange {
        range: None,
        range_length: None,
        text: SOURCE.into(),
    };

    session.change(&uri, 2, &[edit]).unwrap();
    let (found, incomplete) = labels(&session, &uri);

    assert!(found.contains(&"x".to_string()), "{found:?} {incomplete}");
}

#[test]
fn a_member_list_asked_while_the_first_compile_is_on_a_worker_waits_for_it() {
    let mut json = JsonSession::new(Limits::default(), lean_environment());
    let (wake, landed): (_, Receiver<()>) = channel();

    json.compile_on_workers(Arc::new(move || {
        let _ = wake.send(());
    }));
    json.defer_compiles(true);
    let send = |json: &mut JsonSession, message: serde_json::Value| -> Vec<serde_json::Value> {
        json.handle_json(&message.to_string())
            .unwrap()
            .iter()
            .map(|m| serde_json::from_str(m).unwrap())
            .collect()
    };
    let uri = file_uri("/pending/workers.jai").as_str().to_string();

    send(
        &mut json,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"capabilities": {}}}),
    );
    send(
        &mut json,
        json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );
    send(
        &mut json,
        json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri, "languageId": "jai", "version": 1, "text": SOURCE}}}),
    );

    // The document is parsed on a worker first.
    for _ in 0..100 {
        if !json.parsing() {
            break;
        }

        landed
            .recv_timeout(Duration::from_secs(60))
            .expect("the parse lands");
        json.compiles_landed().unwrap();
    }

    // A hover answered without a compile leaves one to make, as the editor's loop then does.
    send(
        &mut json,
        json!({"jsonrpc": "2.0", "id": 3, "method": "textDocument/hover", "params": {
            "textDocument": {"uri": uri}, "position": {"line": 4, "character": 1}}}),
    );
    let _ = json.warm_pending();

    let answers = send(
        &mut json,
        json!({"jsonrpc": "2.0", "id": 2, "method": "textDocument/completion", "params": {
            "textDocument": {"uri": uri}, "position": {"line": 6, "character": 6}}}),
    );
    let reply = answers
        .iter()
        .find(|m| m["id"] == 2)
        .unwrap_or_else(|| panic!("{answers:?}"));
    let items = reply["result"]["items"]
        .as_array()
        .cloned()
        .unwrap_or_default();

    assert!(items.iter().any(|i| i["label"] == "x"), "{reply}");
}

/// A file system whose first read of one file, made on a compile worker, waits until the test
/// lets it go: the compile that reads it stays on its worker meanwhile.
pub(super) struct HeldFs<F = VirtualFs> {
    pub(super) files: F,
    pub(super) held: &'static str,
    /// Whether every compile that reads `held` waits, not only the first.
    pub(super) every: bool,
    pub(super) gate: Mutex<Gate>,
    pub(super) changed: Condvar,
}

#[derive(Default)]
pub(super) struct Gate {
    entered: bool,
    released: bool,
    taken: bool,
}

impl<F> HeldFs<F> {
    pub(super) fn wait_until_entered(&self) {
        let (gate, timeout) = self
            .changed
            .wait_timeout_while(self.gate.lock().unwrap(), Duration::from_secs(60), |g| {
                !g.entered
            })
            .unwrap();

        assert!(!timeout.timed_out() && gate.entered, "no compile read it");
    }

    pub(super) fn release(&self) {
        self.gate.lock().unwrap().released = true;
        self.changed.notify_all();
    }
}

impl<F: FileSystem> FileSystem for HeldFs<F> {
    fn read(&self, path: &Path) -> Option<Vec<u8>> {
        let on_worker = std::thread::current()
            .name()
            .is_some_and(|name| name.starts_with("jailsp-compile"));

        if on_worker && path.ends_with(self.held) {
            let mut gate = self.gate.lock().unwrap();

            if self.every && !gate.released || !gate.taken {
                gate.taken = true;
                gate.entered = true;
                self.changed.notify_all();
                drop(self.changed.wait_while(gate, |g| !g.released).unwrap());
            }
        }

        self.files.read(path)
    }

    fn is_file(&self, path: &Path) -> bool {
        self.files.is_file(path)
    }

    fn is_dir(&self, path: &Path) -> bool {
        self.files.is_dir(path)
    }

    fn list_dir(&self, path: &Path) -> Vec<(String, bool)> {
        self.files.list_dir(path)
    }
}

#[test]
fn a_member_list_is_not_held_back_by_an_older_compile_that_is_still_on_a_worker() {
    let mut files = VirtualFs::default();

    files.insert("/pending/held.jai", &b"held :: 1;"[..]);
    let fs = Arc::new(HeldFs {
        files,
        held: "held.jai",
        every: false,
        gate: Mutex::default(),
        changed: Condvar::new(),
    });
    let environment = Environment {
        services: None,
        fs: fs.clone(),
        options: Arc::new(|_| {
            let mut options = jaic::sema::Options::host();

            options.runtime_support = false;
            options.stack_trace = false;
            options
        }),
    };
    let mut json = JsonSession::new(Limits::default(), environment);
    let (wake, landed): (_, Receiver<()>) = channel();

    json.compile_on_workers(Arc::new(move || {
        let _ = wake.send(());
    }));
    json.defer_compiles(true);
    let send = |json: &mut JsonSession, message: serde_json::Value| -> Vec<serde_json::Value> {
        json.handle_json(&message.to_string())
            .unwrap()
            .iter()
            .map(|m| serde_json::from_str(m).unwrap())
            .collect()
    };
    let uri = file_uri("/pending/main.jai").as_str().to_string();
    let text = format!("#load \"held.jai\";\n{SOURCE}");

    send(
        &mut json,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"capabilities": {}}}),
    );
    send(
        &mut json,
        json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );
    send(
        &mut json,
        json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri, "languageId": "jai", "version": 1, "text": text}}}),
    );

    for _ in 0..100 {
        if !json.parsing() {
            break;
        }

        landed
            .recv_timeout(Duration::from_secs(60))
            .expect("the parse lands");
        json.compiles_landed().unwrap();
    }

    // The compile of the document as it is stays on its worker, reading the held file.
    send(
        &mut json,
        json!({"jsonrpc": "2.0", "id": 3, "method": "textDocument/hover", "params": {
            "textDocument": {"uri": uri}, "position": {"line": 5, "character": 1}}}),
    );
    let _ = json.warm_pending();

    fs.wait_until_entered();

    // The member list needs the compile of other text, which stops that one: it finishes on
    // its worker after the answer, which does not wait for it.
    let answers = send(
        &mut json,
        json!({"jsonrpc": "2.0", "id": 2, "method": "textDocument/completion", "params": {
            "textDocument": {"uri": uri}, "position": {"line": 7, "character": 6}}}),
    );

    fs.release();
    let reply = answers.iter().find(|m| m["id"] == 2);
    let items = reply
        .and_then(|r| r["result"]["items"].as_array().cloned())
        .unwrap_or_default();

    assert!(
        items.iter().any(|i| i["label"] == "x"),
        "{reply:?} {answers:?}"
    );
}

/// Fields have no older compile to come from when the edit's compile is slow: the completion
/// is answered once that compile lands, not with whatever else is in scope.
#[test]
fn unset_fields_wait_for_a_compile_slower_than_the_completion_does() {
    completes_once_the_held_compile_lands(
        "Dog :: struct { name: string; good: bool; }\n\
         main :: () {\n    dog := Dog.{ name = \"Rex\" };\n}\n",
        "Cat :: struct { name: string; #insert \"good: bool;\"; }\n\
         main :: () {\n    cat := Cat.{ name = \"Rex\",  };\n}\n",
        (2, 31),
    );
}

#[test]
fn members_of_a_new_variable_wait_for_a_compile_slower_than_the_completion_does() {
    completes_once_the_held_compile_lands(
        "Dog :: struct { good: bool; }\nmain :: () {\n}\n",
        "Dog :: struct { good: bool; }\nmain :: () {\n    d: Dog; d.\n}\n",
        (2, 14),
    );
}

/// Opens `before`, changes it to `after` with a new `#load` whose compile is held for longer
/// than a completion waits, and asks at `at`: the answer holds `good`, and comes only once the
/// compile landed.
fn completes_once_the_held_compile_lands(before: &str, after: &str, at: (u32, u32)) {
    let mut files = VirtualFs::default();

    files.insert("/pending/held.jai", &b"held :: 1;"[..]);
    let fs = Arc::new(HeldFs {
        files,
        held: "held.jai",
        every: true,
        gate: Mutex::default(),
        changed: Condvar::new(),
    });
    let environment = Environment {
        services: None,
        fs: fs.clone(),
        options: Arc::new(|_| {
            let mut options = jaic::sema::Options::host();

            options.runtime_support = false;
            options.stack_trace = false;
            options
        }),
    };
    let mut json = JsonSession::new(Limits::default(), environment);
    let (wake, landed): (_, Receiver<()>) = channel();

    json.compile_on_workers(Arc::new(move || {
        let _ = wake.send(());
    }));
    json.defer_compiles(true);
    let send = |json: &mut JsonSession, message: serde_json::Value| -> Vec<serde_json::Value> {
        json.handle_json(&message.to_string())
            .unwrap()
            .iter()
            .map(|m| serde_json::from_str(m).unwrap())
            .collect()
    };
    let uri = file_uri("/pending/literal.jai").as_str().to_string();

    send(
        &mut json,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"capabilities": {}}}),
    );
    send(
        &mut json,
        json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );
    send(
        &mut json,
        json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri, "languageId": "jai", "version": 1, "text": before}}}),
    );
    json.flush_publications().unwrap();

    while json.background_waits_for_workers() {
        landed
            .recv_timeout(Duration::from_secs(60))
            .expect("the first check lands");
        json.compiles_landed().unwrap();
    }

    // The new `#load` needs the whole program compiled.
    let now = format!("{after}#load \"held.jai\";\n");

    send(
        &mut json,
        json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
            "textDocument": {"uri": uri, "version": 2}, "contentChanges": [{"text": now}]}}),
    );
    json.flush_publications().unwrap();
    let mut messages = send(
        &mut json,
        json!({"jsonrpc": "2.0", "id": 2, "method": "textDocument/completion", "params": {
            "textDocument": {"uri": uri}, "position": {"line": at.0, "character": at.1},
            "context": {"triggerKind": 1}}}),
    );

    fs.wait_until_entered();
    fs.release();
    assert!(
        !messages.iter().any(|m| m["id"] == 2),
        "answered before the compile it needs landed: {messages:?}"
    );

    while !messages.iter().any(|m| m["id"] == 2) {
        landed
            .recv_timeout(Duration::from_secs(60))
            .expect("the compile the completion waits for lands");
        messages = json
            .compiles_landed()
            .unwrap()
            .iter()
            .map(|m| serde_json::from_str(m).unwrap())
            .collect();
    }

    let answer = messages.iter().find(|m| m["id"] == 2).unwrap();

    assert!(
        answer["result"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["label"] == "good"),
        "{answer}"
    );
}
