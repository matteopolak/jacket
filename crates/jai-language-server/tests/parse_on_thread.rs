//! With the open documents parsed on a thread of their own and an edited body's compile moved to
//! the new text on a worker, a request that comes in right after an edit waits for both and
//! answers from the text as edited.
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use jai_language_server::{JsonSession, Limits};
use serde_json::{Value, json};
use test_support::lsp::lean_environment;

fn send(json: &mut JsonSession, message: &Value) -> Vec<Value> {
    json.handle_json(&message.to_string())
        .unwrap()
        .iter()
        .map(|m| serde_json::from_str(m).unwrap())
        .collect()
}

/// The answer to request `id`, among `messages` or those the workers' wakes bring.
fn answer(
    json: &mut JsonSession,
    woken: &Receiver<()>,
    mut messages: Vec<Value>,
    id: u64,
) -> Value {
    loop {
        if let Some(found) = messages.iter().find(|m| m["id"] == id) {
            return found.clone();
        }

        woken
            .recv_timeout(Duration::from_secs(60))
            .expect("the parse or a compile wakes the loop");
        messages = json
            .compiles_landed()
            .unwrap()
            .iter()
            .map(|m| serde_json::from_str(m).unwrap())
            .collect();
    }
}

fn hover(uri: &str, id: u64, line: u32, character: u32) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "textDocument/hover", "params": {
        "textDocument": {"uri": uri}, "position": {"line": line, "character": character}}})
}

#[test]
fn a_hover_right_after_an_edit_answers_from_the_edited_text() {
    let mut json = JsonSession::new(Limits::default(), lean_environment());
    let (wake, woken) = channel();

    json.compile_on_workers(std::sync::Arc::new(move || {
        let _ = wake.send(());
    }));
    let uri = "file:///parse-on-thread/main.jai";

    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"capabilities": {}}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri, "languageId": "jai", "version": 1,
                "text": "main :: () { first := 1; }\n"}}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
            "textDocument": {"uri": uri, "version": 2},
            "contentChanges": [{"text": "main :: () { second := 1; }\n"}]}}),
    );
    let messages = send(&mut json, &hover(uri, 2, 0, 15));
    let answer = answer(&mut json, &woken, messages, 2);

    assert!(answer["result"].to_string().contains("second"), "{answer}");
}

#[test]
fn a_hover_after_an_edit_in_a_body_answers_from_the_compile_moved_to_the_edited_text() {
    let mut json = JsonSession::new(Limits::default(), lean_environment());
    let (wake, woken) = channel();

    json.compile_on_workers(std::sync::Arc::new(move || {
        let _ = wake.send(());
    }));
    let uri = "file:///settle-on-worker/main.jai";
    let text = "answer :: \"text\";\nmain :: () {\n    a := 1;\n    b := answer;\n}\n";

    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"capabilities": {}}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri, "languageId": "jai", "version": 1, "text": text}}}),
    );
    let messages = send(&mut json, &hover(uri, 2, 3, 4));
    let before = answer(&mut json, &woken, messages, 2);

    assert!(before["result"].to_string().contains("string"), "{before}");
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
            "textDocument": {"uri": uri, "version": 2},
            "contentChanges": [{"range": {"start": {"line": 2, "character": 0},
                "end": {"line": 2, "character": 0}}, "text": "    c := 2.5;\n"}]}}),
    );
    let messages = send(&mut json, &hover(uri, 3, 2, 4));
    let added = answer(&mut json, &woken, messages, 3);
    let messages = send(&mut json, &hover(uri, 4, 4, 4));
    let moved = answer(&mut json, &woken, messages, 4);

    assert!(added["result"].to_string().contains("float"), "{added}");
    assert!(moved["result"].to_string().contains("string"), "{moved}");
}

#[test]
fn document_symbols_right_after_an_edit_answer_from_the_outline_made_ahead() {
    let mut json = JsonSession::new(Limits::default(), lean_environment());
    let (wake, woken) = channel();

    json.compile_on_workers(std::sync::Arc::new(move || {
        let _ = wake.send(());
    }));
    let uri = "file:///outline-on-thread/main.jai";
    let symbols = |id: u64| {
        json!({"jsonrpc": "2.0", "id": id, "method": "textDocument/documentSymbol", "params": {
            "textDocument": {"uri": uri}}})
    };
    let names = |answer: &Value| -> Vec<String> {
        answer["result"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["name"].as_str().unwrap().to_owned())
            .collect()
    };

    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"capabilities": {}}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri, "languageId": "jai", "version": 1,
                "text": "first :: 1;\n"}}}),
    );
    let messages = send(&mut json, &symbols(2));

    assert_eq!(names(&answer(&mut json, &woken, messages, 2)), ["first"]);

    for (version, text, id) in [
        (2, "second :: 2;\n", 3),
        (3, "third :: 3;\nfourth :: 4;\n", 4),
    ] {
        send(
            &mut json,
            &json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
                "textDocument": {"uri": uri, "version": version},
                "contentChanges": [{"text": text}]}}),
        );
        let messages = send(&mut json, &symbols(id));
        let expected: Vec<&str> = text.lines().map(|l| &l[..l.find(' ').unwrap()]).collect();

        assert_eq!(names(&answer(&mut json, &woken, messages, id)), expected);
    }
}

/// A report stored since the client pulled the workspace's is compared with the one it was
/// handed when the next message goes out, which may be while an edited document is parsed:
/// the programs are found from the documents, so that waits for the parse.
#[test]
fn an_edit_while_the_programs_are_indexed_does_not_read_the_document_before_its_parse() {
    let dir = test_support::lsp::project(
        "edit-while-indexed",
        &[
            ("a.jai", "main :: () { x: int = \"text\"; }\n"),
            ("b.jai", "main :: () { y: int = \"text\"; }\n"),
            ("c.jai", "main :: () { z: int = \"text\"; }\n"),
            (
                "jacket.toml",
                "[project]\nentry = [\"a.jai\", \"b.jai\", \"c.jai\"]\n",
            ),
        ],
    );
    let mut json = JsonSession::new(Limits::default(), test_support::lsp::environment());
    let (wake, woken) = channel();

    json.compile_on_workers(std::sync::Arc::new(move || {
        let _ = wake.send(());
    }));
    json.defer_publications(true);
    let uri = test_support::lsp::uri_of(&dir.join("a.jai"));

    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "rootUri": test_support::lsp::uri_of(dir.path()).as_str(), "capabilities": {
                "textDocument": {"diagnostic": {}},
                "workspace": {"diagnostics": {"refreshSupport": true}}}}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {
            "uri": uri.as_str(), "languageId": "jai", "version": 1,
            "text": "main :: () { x: int = \"text\"; }\n"}}}),
    );
    let messages = send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 2, "method": "workspace/diagnostic",
            "params": {"previousResultIds": []}}),
    );

    answer(&mut json, &woken, messages, 2);

    for version in 2..40 {
        // Until another program's report is stored.
        while json.parsing() || json.compiles_waiting() {
            woken.recv_timeout(Duration::from_secs(60)).unwrap();
            json.compiles_landed().unwrap();
        }

        json.background_work().unwrap();
        let out = send(
            &mut json,
            &json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
                "textDocument": {"uri": uri.as_str(), "version": version},
                "contentChanges": [{"text": format!("main :: () {{ x: int = \"{version}\"; }}\n")}]}}),
        );

        assert!(
            !out.iter()
                .any(|m| m["method"] == "window/logMessage" && m["params"]["type"] == 1),
            "{out:?}"
        );
    }
}
