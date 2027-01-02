use jai_language_server::{JsonSession, Limits};
use serde_json::{Value, json};
use test_support::lsp::send;

fn started() -> JsonSession {
    let mut session = JsonSession::new(Limits::default(), test_support::lsp::lean_environment());

    send(
        &mut session,
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }),
    );
    session
}

fn open(session: &mut JsonSession, uri: &str, text: &str) -> Vec<Value> {
    send(
        session,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": { "textDocument": {
                "uri": uri, "languageId": "jai", "version": 1, "text": text,
            } },
        }),
    )
}

#[test]
fn a_failed_change_drops_the_document_and_says_so() {
    let mut session = started();
    let uri = "file:///workspace/main.jai";

    open(&mut session, uri, "a :: 1;\n");
    let reversed = json!({
        "start": { "line": 0, "character": 5 },
        "end": { "line": 0, "character": 1 },
    });
    let out = send(
        &mut session,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didChange",
            "params": {
                "textDocument": { "uri": uri, "version": 2 },
                "contentChanges": [{ "range": reversed, "text": "b" }],
            },
        }),
    );
    let methods: Vec<&str> = out.iter().filter_map(|m| m["method"].as_str()).collect();

    assert!(methods.contains(&"window/showMessage"), "{out:?}");
    let cleared = out
        .iter()
        .find(|m| m["method"] == "textDocument/publishDiagnostics")
        .expect("diagnostics of the dropped document are cleared");

    assert_eq!(cleared["params"]["diagnostics"], json!([]));
    // The stale text is gone: nothing answers from it until the client opens the file again.
    let symbols = send(
        &mut session,
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "textDocument/documentSymbol",
            "params": { "textDocument": { "uri": uri } },
        }),
    );

    assert!(symbols[0].get("error").is_some(), "{symbols:?}");
    // Opening it again resyncs.
    open(&mut session, uri, "b :: 2;\n");
    let symbols = send(
        &mut session,
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "textDocument/documentSymbol",
            "params": { "textDocument": { "uri": uri } },
        }),
    );

    assert!(symbols[0].get("error").is_none(), "{symbols:?}");
}

fn symbols_request(id: i64, uri: &str) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "textDocument/documentSymbol",
        "params": { "textDocument": { "uri": uri } },
    })
    .to_string()
}

fn cancel(id: i64) -> String {
    json!({ "jsonrpc": "2.0", "method": "$/cancelRequest", "params": { "id": id } }).to_string()
}

#[test]
fn a_request_queued_ahead_of_its_cancellation_is_cancelled() {
    let mut session = started();
    let uri = "file:///workspace/main.jai";

    open(&mut session, uri, "a :: 1;\n");
    let batch = [symbols_request(2, uri), symbols_request(3, uri), cancel(3)];
    let answers = session.handle_batch(&batch).unwrap();
    let first: Value = serde_json::from_str(&answers[0][0]).unwrap();
    let second: Value = serde_json::from_str(&answers[1][0]).unwrap();

    assert!(first.get("error").is_none(), "{first}");
    assert_eq!(second["error"]["code"], -32800);
}

#[test]
fn cancellations_that_never_match_do_not_fill_the_store() {
    let mut session = JsonSession::new(
        Limits {
            cancelled_requests: 4,
            ..Limits::default()
        },
        test_support::lsp::lean_environment(),
    );
    let uri = "file:///workspace/main.jai";

    send(
        &mut session,
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }),
    );
    open(&mut session, uri, "a :: 1;\n");

    for id in 100..1000 {
        session
            .cancel_request(jai_language_server::RequestId::Number(id))
            .unwrap();
    }

    let error = |session: &mut JsonSession, id: i64| {
        let answers = session.handle_json(&symbols_request(id, uri)).unwrap();
        let answer: Value = serde_json::from_str(&answers[0]).unwrap();

        answer["error"]["code"].as_i64()
    };

    // The store holds the latest four: the oldest went, and the newest stay.
    assert_eq!(error(&mut session, 100), None);
    assert_eq!(error(&mut session, 995), None);
    assert_eq!(error(&mut session, 996), Some(-32800));
    assert_eq!(error(&mut session, 999), Some(-32800));

    // A full store still takes the next one.
    let batch = [symbols_request(5001, uri), cancel(5001)];
    let answers = session.handle_batch(&batch).unwrap();
    let cancelled: Value = serde_json::from_str(&answers[0][0]).unwrap();

    assert_eq!(cancelled["error"]["code"], -32800);
}


#[test]
fn publications_over_the_output_limit_do_not_end_the_session() {
    let mut session = JsonSession::new(
        Limits {
            output_bytes: 300,
            ..Limits::default()
        },
        test_support::lsp::lean_environment(),
    );

    session.defer_publications(true);
    send(
        &mut session,
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }),
    );
    let broken = "main :: ( { } ) ;;; ( ( ( x := ; y := ; z := ;\n".repeat(20);

    open(&mut session, "file:///workspace/main.jai", &broken);
    let flushed = session
        .flush_publications()
        .expect("the limit is not fatal");
    let logged: Value = serde_json::from_str(&flushed[0]).unwrap();

    assert_eq!(logged["method"], "window/logMessage");
}


#[test]
fn documents_that_are_not_local_files_are_left_alone() {
    let mut session = started();
    let out = open(&mut session, "untitled:Untitled-1", "x :: 1;");

    assert!(out.is_empty(), "{out:?}");
    let out = send(
        &mut session,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didChange",
            "params": {
                "textDocument": { "uri": "untitled:Untitled-1", "version": 2 },
                "contentChanges": [{ "text": "y :: 2;" }],
            },
        }),
    );

    assert!(out.is_empty(), "{out:?}");
}

#[test]
fn a_jai_file_opens_whatever_the_client_calls_its_language() {
    let mut session = started();
    let out = send(
        &mut session,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": { "textDocument": {
                "uri": "file:///workspace/main.jai", "languageId": "Jai", "version": 1,
                "text": "a :: 1;\n",
            } },
        }),
    );

    assert_eq!(out[0]["method"], "textDocument/publishDiagnostics");
    let out = send(
        &mut session,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": { "textDocument": {
                "uri": "file:///workspace/other.jai", "languageId": "plaintext", "version": 1,
                "text": "a :: 1;\n",
            } },
        }),
    );

    assert!(
        out.iter()
            .any(|m| m["method"] == "textDocument/publishDiagnostics"),
        "{out:?}"
    );
}
