#![cfg(not(target_arch = "wasm32"))]
//! The real server over stdio: an unsaved change to a file that another one loads shows in that
//! one's hints and errors, and putting the text back takes it out again.
use std::time::{Duration, Instant};

use serde_json::json;
use test_support::lsp::stdio::Server;
use test_support::lsp::{project, uri_of};

const LIB: &str = "value :: () -> int {\n    return 1;\n}\n";
const LIB_STRING: &str = "value :: () -> string {\n    return \"a\";\n}\n";

const MAIN: &str =
    "#load \"lib.jai\";\n\nmain :: () {\n    got := value();\n    n: int = value();\n}\n";

/// The inlay hints and the errors of `uri`, fetched as a client does after a refresh.
fn view(server: &Server, uri: &str) -> (String, Vec<String>) {
    let limit = Duration::from_secs(60);
    let hints = server.request_within(
        limit,
        "textDocument/inlayHint",
        json!({"textDocument": {"uri": uri},
            "range": {"start": {"line": 0, "character": 0}, "end": {"line": 20, "character": 0}}}),
    );
    let report = server.request_within(
        limit,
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

/// Looks at `uri` each time the server has finished a check until `done` accepts what it shows,
/// for at most 30 seconds.
fn shows(server: &Server, uri: &str, what: &str, done: impl Fn(&str, &[String]) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);

    loop {
        server.discard_received();
        let (hints, errors) = view(server, uri);

        if done(&hints, &errors) {
            return;
        }

        assert!(Instant::now() < deadline, "{what}: {hints} {errors:?}");
        // A client also asks again every so often, done checking or not.
        server.try_wait_within(Duration::from_millis(100), what, |m| {
            m["method"] == "jai/programs" && m["params"]["checking"] == false
        });
    }
}

fn change(server: &Server, uri: &str, version: u32, text: &str) {
    server.notify(
        "textDocument/didChange",
        json!({"textDocument": {"uri": uri, "version": version}, "contentChanges": [{"text": text}]}),
    );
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
    let server = Server::start(env!("CARGO_BIN_EXE_jailsp"));

    server.initialize(json!({
        "workspaceFolders": [{"uri": root.as_str(), "name": "w"}],
        "initializationOptions": {"programStatus": true},
        "capabilities": {"textDocument": {"diagnostic": {}}}}));

    for (uri, text) in [(&lib, LIB), (&main, MAIN)] {
        server.open(uri, text);
    }

    shows(&server, &main, "the int hint", |hints, errors| {
        hints.contains("s64") && errors.is_empty()
    });

    change(&server, &lib, 2, LIB_STRING);
    shows(
        &server,
        &main,
        "the string hint and the type error",
        |hints, errors| hints.contains("string") && !errors.is_empty(),
    );

    change(&server, &lib, 3, LIB);
    shows(
        &server,
        &main,
        "the int hint back and no error",
        |hints, errors| !hints.contains("string") && hints.contains("s64") && errors.is_empty(),
    );
}
