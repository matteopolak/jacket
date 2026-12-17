use jai_language_server::{JsonSession, Limits, RequestId};
use serde_json::{Value, json};

/// Hover text of `answer` after
/// initializing with `capabilities`.
fn hover_with(capabilities: Value) -> Value {
    let mut session = JsonSession::new(Limits::default(), test_support::lsp::lean_environment());

    session.defer_compiles(true);

    send(
        &mut session,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "capabilities": capabilities },
        }),
    );
    send(
        &mut session,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": "file:///workspace/main.jai",
                    "languageId": "jai",
                    "version": 1,
                    "text": "answer :: () -> int {return 42;}\nmain :: () -> int {return answer();}",
                },
            },
        }),
    );
    let out = send(
        &mut session,
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "textDocument/hover",
            "params": {
                "textDocument": { "uri": "file:///workspace/main.jai" },
                "position": { "line": 1, "character": 27 },
            },
        }),
    );
    out[0]["result"]["contents"].clone()
}

#[test]
fn hovers_are_markdown_when_the_client_renders_it() {
    let markdown = hover_with(
        json!({ "textDocument": { "hover": { "contentFormat": ["markdown", "plaintext"] } } }),
    );

    assert_eq!(markdown["kind"], "markdown");
    let value = markdown["value"].as_str().unwrap();

    assert!(
        value.starts_with("```jai\n#scope_export answer :: () -> int\n```"),
        "{value}"
    );

    for capabilities in [
        json!({}),
        json!({ "textDocument": { "hover": { "contentFormat": ["plaintext"] } } }),
    ] {
        let plain = hover_with(capabilities);

        assert_eq!(plain["kind"], "plaintext");
        let value = plain["value"].as_str().unwrap();

        assert!(
            value.starts_with("#scope_export answer :: () -> int"),
            "{value}"
        );
    }
}

fn send(session: &mut JsonSession, message: Value) -> Vec<Value> {
    session
        .handle_json(&message.to_string())
        .unwrap()
        .iter()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}

fn initialize(session: &mut JsonSession) {
    let output = send(
        session,
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }),
    );

    assert_eq!(
        output[0]["result"]["capabilities"]["positionEncoding"],
        "utf-16"
    );
    assert_eq!(
        output[0]["result"]["capabilities"]["experimental"]["jai"]["compileTimeExecution"],
        false
    );
}

#[test]
fn jsonrpc_lifecycle_and_notification_response_rules_are_real() {
    let mut session = JsonSession::new(Limits::default(), test_support::lsp::lean_environment());
    let before = send(
        &mut session,
        json!({ "jsonrpc": "2.0", "id": 0, "method": "textDocument/hover", "params": {} }),
    );

    assert_eq!(before[0]["error"]["code"], -32002);
    initialize(&mut session);
    assert!(
        send(
            &mut session,
            json!({ "jsonrpc": "2.0", "method": "unknown/notification" })
        )
        .is_empty()
    );
    let shutdown = send(
        &mut session,
        json!({ "jsonrpc": "2.0", "id": "stop", "method": "shutdown" }),
    );

    assert_eq!(shutdown[0]["id"], "stop");
    assert!(shutdown[0]["result"].is_null());
    assert!(send(&mut session, json!({ "jsonrpc": "2.0", "method": "exit" })).is_empty());
    assert_eq!(session.exit_status(), Some(0));
}

#[test]
fn versioned_diagnostics_completion_hover_and_definition_use_standard_shapes() {
    let mut session = JsonSession::new(Limits::default(), test_support::lsp::lean_environment());

    initialize(&mut session);
    let text = "answer :: () -> int {return 42;}\nmain :: () {answer();}";
    let open = send(
        &mut session,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": "file:///workspace/main.jai",
                    "languageId": "jai",
                    "version": 1,
                    "text": text,
                },
            },
        }),
    );

    assert_eq!(open[0]["method"], "textDocument/publishDiagnostics");
    assert_eq!(open[0]["params"]["version"], 1);
    assert_eq!(open[0]["params"]["diagnostics"], json!([]));

    for (id, method) in [
        (2, "textDocument/definition"),
        (3, "textDocument/hover"),
        (4, "textDocument/completion"),
    ] {
        let out = send(
            &mut session,
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "method": method,
                "params": {
                    "textDocument": { "uri": "file:///workspace/main.jai" },
                    "position": { "line": 1, "character": 14 },
                },
            }),
        );

        assert!(out[0].get("error").is_none(), "{out:?}");
        assert!(!out[0]["result"].is_null());

        if method == "textDocument/definition" {
            assert_eq!(out[0]["result"][0]["range"]["start"]["line"], 0);
        }

        if method == "textDocument/hover" {
            assert_eq!(out[0]["result"]["contents"]["kind"], "plaintext");
        }

        if method == "textDocument/completion" {
            let answer = out[0]["result"]["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|item| item["label"] == "answer")
                .unwrap();

            assert_eq!(answer["kind"], 3);
            assert!(answer["detail"].as_str().unwrap().contains("-> int"));
        }
    }

    let symbols = send(
        &mut session,
        json!({
            "jsonrpc": "2.0",
            "id": 9,
            "method": "textDocument/documentSymbol",
            "params": { "textDocument": { "uri": "file:///workspace/main.jai" } },
        }),
    );

    assert_eq!(symbols[0]["result"][0]["kind"], 12);
    assert!(symbols[0]["result"][0].get("children").is_none());
    let tokens = send(
        &mut session,
        json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "textDocument/semanticTokens/full",
            "params": { "textDocument": { "uri": "file:///workspace/main.jai" } },
        }),
    );
    let data = tokens[0]["result"]["data"].as_array().unwrap();

    assert!(
        data.as_chunks::<5>()
            .0
            .iter()
            .any(|token| token[3] == 4 && token[4] == 1)
    );
    let changed = send(
        &mut session,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didChange",
            "params": {
                "textDocument": { "uri": "file:///workspace/main.jai", "version": 2 },
                "contentChanges": [{ "text": "main :: (" }],
            },
        }),
    );

    assert_eq!(changed[0]["params"]["version"], 2);
    assert_eq!(changed[0]["params"]["diagnostics"][0]["severity"], 1);
    assert_eq!(changed[0]["params"]["diagnostics"][0]["code"], "parser");
    assert!(
        !changed[0]["params"]["diagnostics"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let closed = send(
        &mut session,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didClose",
            "params": { "textDocument": { "uri": "file:///workspace/main.jai" } },
        }),
    );

    assert_eq!(closed[0]["params"]["diagnostics"], json!([]));
}

#[test]
fn queued_cancellation_and_completed_responses_have_distinct_semantics() {
    let mut session = JsonSession::new(Limits::default(), test_support::lsp::lean_environment());

    initialize(&mut session);
    session.cancel_request(RequestId::Number(7)).unwrap();
    let output = send(
        &mut session,
        json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "textDocument/documentSymbol",
            "params": { "textDocument": { "uri": "file:///workspace/missing.jai" } },
        }),
    );

    assert_eq!(output[0]["error"]["code"], -32800);
    session.cancel_request(RequestId::Number(1)).unwrap();
    let repeated = send(
        &mut session,
        json!({ "jsonrpc": "2.0", "id": 1, "method": "shutdown" }),
    );

    assert!(repeated[0].get("error").is_none());
}

#[test]
fn malformed_json_invalid_identifiers_and_message_limits_fail_explicitly() {
    let mut session = JsonSession::new(Limits::default(), test_support::lsp::lean_environment());
    let output: Value = serde_json::from_str(&session.handle_json("{").unwrap()[0]).unwrap();

    assert_eq!(output["error"]["code"], -32700);
    assert!(output["id"].is_null());
    let invalid = send(
        &mut session,
        json!({ "jsonrpc": "2.0", "id": true, "method": "initialize" }),
    );

    assert_eq!(invalid[0]["error"]["code"], -32600);
    let mut tiny = JsonSession::new(
        Limits {
            message_bytes: 4,
            ..Limits::default()
        },
        test_support::lsp::lean_environment(),
    );

    assert!(tiny.handle_json("{\"x\":1}").is_err());
}

#[test]
fn deferred_publications_wait_for_the_flush_and_use_the_latest_text() {
    let mut session = JsonSession::new(Limits::default(), test_support::lsp::lean_environment());

    session.defer_publications(true);
    initialize(&mut session);
    let uri = "file:///workspace/main.jai";
    let open = |version: i32, text: &str| {
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didChange",
            "params": {
                "textDocument": { "uri": uri, "version": version },
                "contentChanges": [{ "text": text }],
            },
        })
    };

    assert!(
        send(
            &mut session,
            json!({
                "jsonrpc": "2.0",
                "method": "textDocument/didOpen",
                "params": { "textDocument": {
                    "uri": uri, "languageId": "jai", "version": 1, "text": "a :: 1;",
                } },
            })
        )
        .is_empty()
    );
    assert!(send(&mut session, open(2, "a :: 2;")).is_empty());
    assert!(send(&mut session, open(3, "a :: 3;")).is_empty());
    assert!(session.publications_pending());
    let flushed: Vec<Value> = session
        .flush_publications()
        .unwrap()
        .iter()
        .map(|m| serde_json::from_str(m).unwrap())
        .collect();

    assert_eq!(flushed.len(), 1);
    assert_eq!(flushed[0]["method"], "textDocument/publishDiagnostics");
    assert_eq!(flushed[0]["params"]["version"], 3);
    assert!(!session.publications_pending());
    assert!(session.flush_publications().unwrap().is_empty());
}

#[test]
fn doc_comments_reach_hover_and_completion_resolve_is_advertised() {
    let mut session = JsonSession::new(Limits::default(), test_support::lsp::lean_environment());
    let init = send(
        &mut session,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "capabilities": { "textDocument": {
                "hover": { "contentFormat": ["markdown"] },
            } } },
        }),
    );

    assert_eq!(
        init[0]["result"]["capabilities"]["completionProvider"]["resolveProvider"],
        true
    );
    let text = "// Gives the answer.\n//\n// ```\n// x := answer();\n// ```\nanswer :: () -> int {return 42;}\nmain :: () -> int {return answer();}";

    send(
        &mut session,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": { "textDocument": {
                "uri": "file:///workspace/main.jai",
                "languageId": "jai",
                "version": 1,
                "text": text,
            } },
        }),
    );
    let out = send(
        &mut session,
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "textDocument/hover",
            "params": {
                "textDocument": { "uri": "file:///workspace/main.jai" },
                "position": { "line": 6, "character": 27 },
            },
        }),
    );
    let value = out[0]["result"]["contents"]["value"].as_str().unwrap();

    assert!(
        value.contains("Gives the answer.\n\n```jai\nx := answer();\n```"),
        "{value}"
    );
    let item = json!({ "label": "answer", "data": { "document": "file:///workspace/main.jai", "path": "/nowhere.jai", "offset": 0 } });
    let resolved = send(
        &mut session,
        json!({ "jsonrpc": "2.0", "id": 3, "method": "completionItem/resolve", "params": item }),
    );

    assert_eq!(resolved[0]["result"]["label"], "answer");
}

#[test]
fn request_ids_may_be_any_whole_number_and_are_echoed_as_received() {
    for raw in ["1.0", "7", "-4", "9007199254740993", "\"abc\"", "\"1\""] {
        let mut session =
            JsonSession::new(Limits::default(), test_support::lsp::lean_environment());

        initialize(&mut session);
        let request = format!(r#"{{"jsonrpc":"2.0","id":{raw},"method":"shutdown"}}"#);
        let output: Value =
            serde_json::from_str(&session.handle_json(&request).unwrap()[0]).unwrap();

        assert_eq!(output["id"].to_string(), raw);
        assert!(output.get("error").is_none(), "{raw}");
    }

    let mut session = JsonSession::new(Limits::default(), test_support::lsp::lean_environment());

    for raw in ["1.5", "true", "null", "1e300"] {
        let request = format!(r#"{{"jsonrpc":"2.0","id":{raw},"method":"shutdown"}}"#);
        let output: Value =
            serde_json::from_str(&session.handle_json(&request).unwrap()[0]).unwrap();

        assert_eq!(output["error"]["code"], -32600, "{raw}");
    }
}

#[test]
fn a_cancellation_matches_the_same_number_written_either_way() {
    let mut session = JsonSession::new(Limits::default(), test_support::lsp::lean_environment());

    initialize(&mut session);
    let cancel = r#"{"jsonrpc":"2.0","method":"$/cancelRequest","params":{"id":7}}"#;

    session.handle_json(cancel).unwrap();
    let request = r#"{"jsonrpc":"2.0","id":7.0,"method":"textDocument/documentSymbol","params":{"textDocument":{"uri":"file:///workspace/missing.jai"}}}"#;
    let output: Value = serde_json::from_str(&session.handle_json(request).unwrap()[0]).unwrap();

    assert_eq!(output["error"]["code"], -32800);
    assert_eq!(output["id"].to_string(), "7.0");
}
