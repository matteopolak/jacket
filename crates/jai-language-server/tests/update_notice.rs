//! The newer-release message: sent once, when the client initializes, as `window/showMessage`
//! (Info) unless the client says it handles updates itself, and not at all when no release is
//! newer. The check is a fake here; the cache and the lookup are `jacket_config::update`'s.
use std::cell::Cell;
use std::rc::Rc;

use jai_language_server::{JsonSession, Limits, UpdateAvailable};
use serde_json::{Value, json};

const MESSAGE: &str = "jacket 0.43.0 is available (you have 0.42.0); run `jacket upgrade`";

fn session(found: Option<UpdateAvailable>, asked: &Rc<Cell<u32>>) -> JsonSession {
    let mut s = JsonSession::with_environment(Limits::default(), test_support::lsp::environment());
    let asked = Rc::clone(asked);

    s.set_update_check(Box::new(move || {
        asked.set(asked.get() + 1);
        found.clone()
    }));
    s
}

fn newer() -> Option<UpdateAvailable> {
    Some(UpdateAvailable {
        latest: "0.43.0".into(),
        current: "0.42.0".into(),
    })
}

fn call(s: &mut JsonSession, id: Option<u64>, method: &str, params: Value) -> Vec<Value> {
    let mut message = json!({ "jsonrpc": "2.0", "method": method, "params": params });

    if let Some(id) = id {
        message["id"] = json!(id);
    }

    s.handle_json(&message.to_string())
        .unwrap()
        .iter()
        .map(|m| serde_json::from_str(m).unwrap())
        .collect()
}

fn initialize(s: &mut JsonSession, options: Value) -> Vec<Value> {
    call(
        s,
        Some(1),
        "initialize",
        json!({ "capabilities": {}, "initializationOptions": options }),
    )
}

fn of_method<'a>(messages: &'a [Value], method: &str) -> Vec<&'a Value> {
    messages.iter().filter(|m| m["method"] == method).collect()
}

#[test]
fn a_newer_release_is_shown_once_as_an_info_message() {
    let asked = Rc::new(Cell::new(0));
    let mut s = session(newer(), &asked);
    let messages = initialize(&mut s, json!({}));
    let shown = of_method(&messages, "window/showMessage");

    assert_eq!(shown.len(), 1, "{messages:#?}");
    assert_eq!(shown[0]["params"], json!({ "type": 3, "message": MESSAGE }));
    // After the answer to `initialize`, never before it.
    assert_eq!(messages[0]["id"], 1, "{messages:#?}");

    let later = call(&mut s, None, "initialized", json!({}));

    assert!(
        of_method(&later, "window/showMessage").is_empty(),
        "{later:#?}"
    );
    assert_eq!(asked.get(), 1);
}

#[test]
fn a_client_that_handles_updates_gets_the_facts_and_no_message() {
    let asked = Rc::new(Cell::new(0));
    let mut s = session(newer(), &asked);
    let messages = initialize(&mut s, json!({ "handlesUpdates": true }));

    assert!(
        of_method(&messages, "window/showMessage").is_empty(),
        "{messages:#?}"
    );

    let sent = of_method(&messages, "jai/updateAvailable");

    assert_eq!(sent.len(), 1, "{messages:#?}");
    assert_eq!(
        sent[0]["params"],
        json!({ "latest": "0.43.0", "current": "0.42.0", "message": MESSAGE })
    );
    // The check still ran: it is what starts the background lookup.
    assert_eq!(asked.get(), 1);
}

#[test]
fn no_newer_release_sends_nothing() {
    let asked = Rc::new(Cell::new(0));
    let mut s = session(None, &asked);
    let messages = initialize(&mut s, json!({}));

    assert!(
        of_method(&messages, "window/showMessage").is_empty(),
        "{messages:#?}"
    );
    assert!(of_method(&messages, "jai/updateAvailable").is_empty());
    assert_eq!(asked.get(), 1);
}

#[test]
fn a_session_without_a_check_says_nothing() {
    let mut s = JsonSession::with_environment(Limits::default(), test_support::lsp::environment());
    let messages = initialize(&mut s, json!({}));

    assert!(
        of_method(&messages, "window/showMessage").is_empty(),
        "{messages:#?}"
    );
}
