//! A panic in one request leaves the server running; settings files that do not parse are
//! reported to the client once.
use jai_language_server::{JsonSession, Limits};
use serde_json::{Value, json};
use test_support::lsp::server::{Diagnostic, Doc, Server, Setup};

fn send(session: &mut JsonSession, message: Value) -> Vec<Value> {
    session
        .handle_json(&message.to_string())
        .unwrap()
        .iter()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}

fn open(session: &mut JsonSession, uri: &str, text: &str) -> Vec<Value> {
    send(
        session,
        json!({ "jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": { "uri": uri, "languageId": "jai", "version": 1, "text": text },
        } }),
    )
}

#[cfg(debug_assertions)]
#[test]
fn a_panic_is_an_error_response_and_the_server_keeps_working() {
    let mut s = JsonSession::new(Limits::default(), test_support::lsp::lean_environment());

    send(
        &mut s,
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }),
    );
    let uri = "file:///resilience/main.jai";

    open(&mut s, uri, "answer :: 42;\nmain :: () {}\n");
    let out = send(
        &mut s,
        json!({ "jsonrpc": "2.0", "id": 2, "method": "jai/debugPanic" }),
    );

    assert_eq!(out[0]["error"]["code"], -32603, "{out:?}");
    assert!(
        out[0]["error"]["message"]
            .as_str()
            .unwrap()
            .contains("jai/debugPanic")
    );
    // As a notification: logged, no response.
    let out = send(
        &mut s,
        json!({ "jsonrpc": "2.0", "method": "jai/debugPanic" }),
    );

    assert_eq!(out[0]["method"], "window/logMessage", "{out:?}");
    // The open document is still there and requests still work.
    let out = send(
        &mut s,
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "textDocument/documentSymbol",
            "params": { "textDocument": { "uri": uri } },
        }),
    );

    assert_eq!(out[0]["result"].as_array().unwrap().len(), 2, "{out:?}");
}

fn popups(server: &mut Server) -> Vec<String> {
    server
        .take_messages()
        .iter()
        .filter(|m| m["method"] == "window/showMessage")
        .map(|m| m["params"]["message"].as_str().unwrap().to_string())
        .collect()
}

/// The diagnostics of `doc`, from `source`.
fn from_source(server: &mut Server, doc: &Doc, source: &str) -> Vec<Diagnostic> {
    server
        .diagnostics(doc)
        .into_iter()
        .filter(|d| d.source == source)
        .collect()
}

/// The last publication for `doc` among `messages`: the source and severity of each diagnostic.
fn published(messages: &[Value], doc: &Doc) -> Option<Vec<(String, u64)>> {
    messages
        .iter()
        .rev()
        .find(|m| {
            m["method"] == "textDocument/publishDiagnostics" && m["params"]["uri"] == doc.uri()
        })
        .map(|m| {
            m["params"]["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .map(|d| {
                    let source = d["source"].as_str().unwrap_or_default().to_string();

                    (source, d["severity"].as_u64().unwrap())
                })
                .collect()
        })
}

#[test]
fn a_broken_settings_file_is_published_and_holds_back_the_jai_diagnostics() {
    let mut s = Setup::stdlib().start();
    let broken = "[lint.rules\nunused_variable = \"deny\"\n";
    let mut config = s.open("jacket.toml", broken);

    assert_eq!(from_source(&mut s, &config, "jacket").len(), 1);
    assert_eq!(popups(&mut s), Vec::<String>::new());
    let main = s.open("main.jai", "main :: () {\n    x := 1;\n}\n");

    assert_eq!(from_source(&mut s, &main, "jaic"), []);
    assert_eq!(popups(&mut s), Vec::<String>::new());
    // Fixed: the lints are back.
    s.replace(&mut config, "[lint.rules]\nunused_variable = \"deny\"\n");
    s.save(&config);

    assert_eq!(from_source(&mut s, &config, "jacket"), []);
    assert_eq!(from_source(&mut s, &main, "jaic").len(), 1);
    // Broken again: held back again.
    s.replace(&mut config, broken);
    s.save(&config);

    assert_eq!(from_source(&mut s, &config, "jacket").len(), 1);
    assert_eq!(from_source(&mut s, &main, "jaic"), []);
}

#[test]
fn a_bad_project_file_is_a_diagnostic_not_a_popup() {
    let mut s = Setup::stdlib().start();
    let config = s.open("jacket.toml", "[project]\nentry = 3\n");
    let problems = from_source(&mut s, &config, "jacket");

    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].message.contains("an array of strings"),
        "{problems:?}"
    );
    let main = s.open("main.jai", "main :: () {\n    prin\n}\n");
    let _ = s.diagnostics(&main);
    let _ = s.completion(&main, "prin|");
    let found = popups(&mut s);

    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn completion_items_replace_the_whole_word_in_utf16() {
    // The emoji is two UTF-16 units; the cursor is in the middle of `render_all`.
    let text = "render_all :: () {}\nmain :: () {\n    s := \"😀\"; rend_er_all();\n}\n#imp\n";
    let (mut s, main) = Setup::stdlib().open(text);
    let list = s.completion(&main, "rend|_er_all");
    let item = list.item("render_all");

    assert_eq!(item.sent()["textEdit"]["newText"], "render_all");
    assert_eq!(item.replace, Some(main.range("|rend_er_all|")));
    assert!(item.sent().get("insertText").is_none());
    // A directive's range includes its `#`.
    let list = s.completion(&main, "#imp|");
    let import = list.item("#import");

    assert_eq!(import.replace, Some(main.range("|#imp|")));
}

#[test]
fn unfinished_config_edits_do_not_apply_or_warn_until_saved() {
    const MAIN: &str = "main :: () { x:=1; }\n";
    let mut s = Setup::stdlib().start();
    let mut config = s.open("jacket.toml", "[lint.rules]\nunused_variable=\"deny\"\n");
    let mut main = s.open("main.jai", MAIN);
    let _ = s.diagnostics(&main);
    let _ = s.take_messages();

    for text in ["import-path =", "import-path = a", "import-path = ab"] {
        s.replace(&mut config, text);
        s.replace(&mut main, MAIN);
        let _ = s.diagnostics(&main);
        let out = s.take_messages();

        assert!(
            out.iter().all(|m| m["method"] != "window/showMessage"),
            "{out:?}"
        );
        assert!(
            published(&out, &main).is_some_and(|ds| ds
                .iter()
                .any(|(source, severity)| source == "jaic" && *severity == 1)),
            "{text}: {out:?}"
        );
    }

    for _ in 0..2 {
        s.save(&config);
        let _ = s.diagnostics(&main);
        let out = s.take_messages();

        assert!(
            out.iter().all(|m| m["method"] != "window/showMessage"),
            "{out:?}"
        );
        let jacket = published(&out, &config).unwrap_or_default();

        assert_eq!(
            jacket
                .iter()
                .filter(|(source, _)| source == "jacket")
                .count(),
            1,
            "{out:?}"
        );
        assert!(from_source(&mut s, &main, "jaic").is_empty(), "{out:?}");
    }

    s.replace(&mut config, "[lint.rules]\nunused_variable=\"allow\"\n");
    s.save(&config);
    let _ = s.diagnostics(&main);
    let out = s.take_messages();

    assert!(
        out.iter().all(|m| m["method"] != "window/showMessage"),
        "{out:?}"
    );
    assert!(!out.iter().any(|m| {
        m["params"]["diagnostics"]
            .as_array()
            .is_some_and(|ds| ds.iter().any(|d| d["source"] == "jaic"))
    }));
}
