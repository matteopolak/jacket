//! A client that lets the server register file watchers gets the server's own, so every client
//! (not only one that configures its own watcher) tells it about disk changes.
use serde_json::{Value, json};
use test_support::lsp::server::Setup;

/// What the server sends once a client with `capabilities` says it is initialized.
fn initialized(capabilities: &Value) -> Vec<Value> {
    Setup::lean()
        .capabilities(capabilities.clone())
        .start()
        .take_messages()
}

#[test]
fn sources_and_settings_are_registered_when_the_client_allows_it() {
    let sent = initialized(
        &json!({"workspace": {"didChangeWatchedFiles": {"dynamicRegistration": true}}}),
    );

    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0]["method"], "client/registerCapability");
    let registration = &sent[0]["params"]["registrations"][0];

    assert_eq!(registration["method"], "workspace/didChangeWatchedFiles");
    let globs: Vec<&str> = registration["registerOptions"]["watchers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["globPattern"].as_str().unwrap())
        .collect();

    assert_eq!(globs, ["**/*.jai", "**/jacket.toml"]);
}

#[test]
fn nothing_is_registered_for_a_client_that_does_not_allow_it() {
    assert!(initialized(&json!({})).is_empty());
    assert!(
        initialized(
            &json!({"workspace": {"didChangeWatchedFiles": {"dynamicRegistration": false}}})
        )
        .is_empty()
    );
}
