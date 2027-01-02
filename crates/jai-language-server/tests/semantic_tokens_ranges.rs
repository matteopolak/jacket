//! Semantic tokens for a range of the document, and as an edit of the previous answer.
use jai_language_server::{JsonSession, Limits};
use serde_json::{Value, json};
use test_support::lsp::server::{Setup, Token};

const URI: &str = "file:///workspace/tokens.jai";
const TEXT: &str = "first :: () -> int { return 1; }\nsecond :: () -> int { return 2; }\nthird :: () -> int { return 3; }\n";

fn send(session: &mut JsonSession, message: Value) -> Vec<Value> {
    session
        .handle_json(&message.to_string())
        .unwrap()
        .iter()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}

fn opened() -> JsonSession {
    let mut session = JsonSession::new(Limits::default(), test_support::lsp::lean_environment());

    send(
        &mut session,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
    );
    send(
        &mut session,
        json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {
            "uri": URI, "languageId": "jai", "version": 1, "text": TEXT}}}),
    );
    session
}

fn request(session: &mut JsonSession, id: u64, method: &str, params: Value) -> Value {
    let out = send(
        session,
        json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}),
    );
    out[0]["result"].clone()
}

fn integers(value: &Value) -> Vec<u64> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap())
        .collect()
}

#[test]
fn the_capabilities_offer_range_and_delta() {
    let mut session = JsonSession::new(Limits::default(), test_support::lsp::lean_environment());
    let out = send(
        &mut session,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
    );
    let provider = &out[0]["result"]["capabilities"]["semanticTokensProvider"];

    assert_eq!(provider["range"], true);
    assert_eq!(provider["full"]["delta"], true);
}

#[test]
fn a_range_holds_the_tokens_that_start_in_it() {
    let (mut server, main) = Setup::lean().open(TEXT);
    let all = server.semantic_tokens(&main);
    // Encoded from the start of the document, so the first token's line is absolute.
    let found =
        server.semantic_tokens_range(&main, main.range("|second :: () -> int { return 2; }\n|"));
    let expected: Vec<Token> = all
        .into_iter()
        .filter(|token| token.position.line == 1)
        .collect();

    assert!(!expected.is_empty());
    assert_eq!(found, expected);
}

#[test]
fn a_delta_is_the_edit_from_the_last_answer() {
    let mut session = opened();
    let first = request(
        &mut session,
        2,
        "textDocument/semanticTokens/full",
        json!({"textDocument": {"uri": URI}}),
    );
    let before = integers(&first["data"]);

    send(
        &mut session,
        json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
            "textDocument": {"uri": URI, "version": 2},
            "contentChanges": [{"text": TEXT.replace("second", "renamed_second")}]}}),
    );
    let delta = request(
        &mut session,
        3,
        "textDocument/semanticTokens/full/delta",
        json!({"textDocument": {"uri": URI}, "previousResultId": first["resultId"]}),
    );
    let edits = delta["edits"]
        .as_array()
        .expect("an edit, not the whole array");

    assert_eq!(edits.len(), 1);
    let start = edits[0]["start"].as_u64().unwrap() as usize;
    let delete = edits[0]["deleteCount"].as_u64().unwrap() as usize;
    let mut patched = before.clone();

    patched.splice(start..start + delete, integers(&edits[0]["data"]));
    let full = request(
        &mut session,
        4,
        "textDocument/semanticTokens/full",
        json!({"textDocument": {"uri": URI}}),
    );

    assert_eq!(patched, integers(&full["data"]));
    assert_ne!(patched, before);
}

#[test]
fn a_delta_against_an_unknown_result_is_the_whole_answer() {
    let mut session = opened();
    let delta = request(
        &mut session,
        2,
        "textDocument/semanticTokens/full/delta",
        json!({"textDocument": {"uri": URI}, "previousResultId": "nothing"}),
    );

    assert!(delta["edits"].is_null());
    assert!(!integers(&delta["data"]).is_empty());
}

#[test]
fn the_result_id_follows_the_tokens_not_how_many_were_asked_for() {
    let params = json!({"textDocument": {"uri": URI}});
    let mut session = opened();
    let first = request(
        &mut session,
        2,
        "textDocument/semanticTokens/full",
        params.clone(),
    );
    let again = request(
        &mut session,
        3,
        "textDocument/semanticTokens/full",
        params.clone(),
    );
    let other = request(
        &mut opened(),
        2,
        "textDocument/semanticTokens/full",
        params.clone(),
    );

    assert_eq!(first["resultId"], again["resultId"]);
    assert_eq!(first["resultId"], other["resultId"]);

    send(
        &mut session,
        json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
            "textDocument": {"uri": URI, "version": 2},
            "contentChanges": [{"text": TEXT.replace("second", "renamed_second")}]}}),
    );
    let edited = request(&mut session, 4, "textDocument/semanticTokens/full", params);

    assert_ne!(first["resultId"], edited["resultId"]);
}
