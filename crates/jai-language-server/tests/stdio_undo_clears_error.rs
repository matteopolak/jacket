#![cfg(not(target_arch = "wasm32"))]
//! The real server over stdio, driven as an editor that pulls diagnostics drives it: an edit
//! that is undone leaves no error behind, however soon after it the undo comes.
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use test_support::lsp::stdio::Server;
use test_support::lsp::uri_of;

const CLEAN: &str = "give :: () -> int {\n    value := 1;\n    value += 1;\n    return value;\n}\n";
const BROKEN: &str = "give :: () -> int {\n    value := 1;\n    value += 1;\n    return valu;\n}\n";

/// Pulls the document's diagnostics the way an editor does, again each time the server asks for
/// a refresh, until `done` accepts the errors shown or `seconds` pass. The last errors seen are
/// returned.
fn pulled_until(
    server: &Server,
    uri: &str,
    last_result: &mut Value,
    seconds: u64,
    done: impl Fn(&[String]) -> bool,
) -> Vec<String> {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    let mut shown: Vec<String> = Vec::new();

    while Instant::now() < deadline {
        server.discard_received();
        let id = server.send_request(
            "textDocument/diagnostic",
            json!({"identifier": "jai", "textDocument": {"uri": uri},
                "previousResultId": last_result}),
        );

        let Some(answer) = server.try_answer_within(Duration::from_secs(5), id) else {
            continue;
        };

        *last_result = answer["resultId"].clone();
        shown = errors(&answer["items"]);

        if done(&shown) {
            break;
        }

        // An editor also asks again every so often, refresh or not.
        server.try_wait_within(Duration::from_millis(100), "a diagnostics refresh", |m| {
            m["method"] == "workspace/diagnostic/refresh"
        });
    }

    shown
}

/// The messages of the errors among `diagnostics`.
fn errors(diagnostics: &Value) -> Vec<String> {
    diagnostics
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d["severity"] == 1)
        .map(|d| d["message"].as_str().unwrap_or_default().to_string())
        .collect()
}

/// The errors a workspace pull lists for `uri` at `version`, once it lists them for it.
fn workspace_errors(server: &Server, uri: &str, version: i32) -> Vec<String> {
    let answer = server.request_within(
        Duration::from_secs(30),
        "workspace/diagnostic",
        json!({"identifier": "jai", "previousResultIds": []}),
    );

    answer["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["uri"] == uri && item["version"] == version)
        .flat_map(|item| errors(&item["items"]))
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

    server.notify(
        "textDocument/didChange",
        json!({"textDocument": {"uri": uri, "version": version}, "contentChanges": [{
            "range": {"start": {"line": 3, "character": start}, "end": {"line": 3, "character": end}},
            "text": inserted}]}),
    );

    // What an editor asks of the server after each keystroke.
    let document = json!({"uri": uri});
    let range = json!({"start": {"line": 0, "character": 0}, "end": {"line": 9, "character": 0}});

    for (method, params) in [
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
    ] {
        server.send_request(method, params);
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
    let server = Server::start(env!("CARGO_BIN_EXE_jailsp"));
    let mut last = Value::Null;

    server.initialize(json!({
        "workspaceFolders": [{"uri": root.as_str(), "name": "w"}],
        "capabilities": {
            "textDocument": {"diagnostic": {}},
            "workspace": {"diagnostics": {"refreshSupport": true}}}}));
    server.open(&uri, CLEAN);
    let clean = pulled_until(&server, &uri, &mut last, 60, <[String]>::is_empty);

    assert!(clean.is_empty(), "{clean:?}");
    let mut version = 1;

    for pause in pauses {
        version += 1;
        change(&server, &uri, version, BROKEN);

        if *pause > Duration::from_millis(100) {
            let broken = pulled_until(&server, &uri, &mut last, 30, |errors| !errors.is_empty());

            assert!(!broken.is_empty(), "the error was never shown");
        } else {
            std::thread::sleep(*pause);
        }

        version += 1;
        change(&server, &uri, version, CLEAN);
        let left = pulled_until(&server, &uri, &mut last, 30, <[String]>::is_empty);

        assert!(left.is_empty(), "the error stayed after the undo: {left:?}");
    }

    let listed = workspace_errors(&server, &uri, version);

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
