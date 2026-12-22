//! Which of a project's programs are checked while nobody asks about them: asked the first time
//! the project is opened (with only what the open files need checked until the answer), kept
//! for the project in the server's folder, changed by `jai/setIndexing`, or set by the
//! `indexing` setting, which is then not asked.
use jai_language_server::{JsonSession, Limits};
use serde_json::{Value, json};
use test_support::lsp::{environment, project, uri_of};
use test_support::tmp::TempDir;

const FILES: &[(&str, &str)] = &[
    ("jacket.toml", "[project]\nentry = [\"a.jai\", \"b.jai\"]\n"),
    ("a.jai", "main :: () {}\n"),
    ("b.jai", "main :: () { x: int = \"no\"; }\n"),
    ("tests/t.jai", "main :: () { y: int = \"no\"; }\n"),
];

fn send(json: &mut JsonSession, message: &Value) -> Vec<Value> {
    parse(json.handle_json(&message.to_string()).unwrap())
}

fn parse(out: Vec<String>) -> Vec<Value> {
    out.iter()
        .map(|m| serde_json::from_str(m).unwrap())
        .collect()
}

/// A session on `dir` keeping its choices in `store`, initialized with `options`: it and what
/// the `initialized` notification sent.
fn start(dir: &std::path::Path, store: &TempDir, options: Value) -> (JsonSession, Vec<Value>) {
    let mut json = JsonSession::new(Limits::default(), environment());
    let mut options = options;

    options["programStatus"] = json!(true);
    json.set_index_store(Some(store.path().to_path_buf()));
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "capabilities": {},
            "initializationOptions": options,
            "workspaceFolders": [{"uri": uri_of(dir).as_str(), "name": "w"}]}}),
    );
    let out = send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );

    (json, out)
}

/// The transport's idle loop to its end: every message sent meanwhile.
fn settle(json: &mut JsonSession) -> Vec<Value> {
    let mut out = Vec::new();

    for _ in 0..500 {
        out.extend(parse(json.program_status().unwrap()));

        if !json.has_background_work() {
            out.extend(parse(json.program_status().unwrap()));
            return out;
        }

        out.extend(parse(json.background_work().unwrap()));
    }

    panic!("background work never ended");
}

fn question(messages: &[Value]) -> Option<&Value> {
    messages
        .iter()
        .find(|m| m["method"] == "window/showMessageRequest")
}

fn answer(json: &mut JsonSession, title: &str) -> Vec<Value> {
    send(
        json,
        &json!({"jsonrpc": "2.0", "id": "jai-indexing", "result": {"title": title}}),
    )
}

/// The errors last published for the closed file `name`, `None` when none were.
fn errors_of(messages: &[Value], name: &str) -> Option<usize> {
    messages
        .iter()
        .rev()
        .find(|m| {
            m["method"] == "textDocument/publishDiagnostics"
                && m["params"]["uri"]
                    .as_str()
                    .is_some_and(|u| u.ends_with(&format!("/{name}")))
        })
        .map(|m| {
            m["params"]["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|d| d["severity"] == 1)
                .count()
        })
}

fn last_status(messages: &[Value]) -> Value {
    messages
        .iter()
        .rev()
        .find(|m| m["method"] == "jai/programs")
        .map(|m| m["params"].clone())
        .expect("a status was sent")
}

#[test]
fn the_first_open_asks_and_checks_only_open_files_until_the_answer() {
    let dir = project("indexing-ask", FILES);
    let store = TempDir::new("jailsp-indexing-store");
    let (mut json, out) = start(dir.path(), &store, json!({}));
    let asked = question(&out).expect("the question is asked");
    let titles: Vec<_> = asked["params"]["actions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["title"].as_str().unwrap())
        .collect();

    assert_eq!(
        titles,
        ["Programs only", "All programs and tests", "Open files only"]
    );
    let out = settle(&mut json);

    assert_eq!(errors_of(&out, "b.jai"), None, "{out:?}");
    assert_eq!(errors_of(&out, "t.jai"), None);
    let status = last_status(&out);

    assert_eq!(status["indexing"], "open");
    assert!(
        status["programs"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["unloaded"] == true),
        "{status}"
    );

    // One program loaded by hand is checked.
    let b = uri_of(&dir.path().join("b.jai"));
    let mut out = send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "jai/reloadPrograms", "params": {"uri": b.as_str()}}),
    );

    out.extend(settle(&mut json));

    assert_eq!(errors_of(&out, "b.jai"), Some(1), "{out:?}");
    assert_eq!(errors_of(&out, "t.jai"), None);
}

#[test]
fn the_answer_is_applied_and_kept_for_the_next_session() {
    let dir = project("indexing-answer", FILES);
    let store = TempDir::new("jailsp-indexing-store");
    let (mut json, _) = start(dir.path(), &store, json!({}));

    settle(&mut json);
    let mut out = answer(&mut json, "Programs only");

    out.extend(settle(&mut json));

    assert_eq!(errors_of(&out, "b.jai"), Some(1), "{out:?}");
    assert_eq!(errors_of(&out, "t.jai"), None, "tests are left out");
    assert_eq!(last_status(&out)["indexing"], "programs");

    let (mut again, out) = start(dir.path(), &store, json!({}));

    assert!(question(&out).is_none(), "not asked again: {out:?}");
    let out = settle(&mut again);

    assert_eq!(errors_of(&out, "b.jai"), Some(1));
    assert_eq!(errors_of(&out, "t.jai"), None);
}

#[test]
fn set_indexing_changes_the_choice_and_keeps_it() {
    let dir = project("indexing-set", FILES);
    let store = TempDir::new("jailsp-indexing-store");
    let (mut json, _) = start(dir.path(), &store, json!({}));

    answer(&mut json, "Programs only");
    settle(&mut json);
    let mut out = send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "jai/setIndexing", "params": {"indexing": "all"}}),
    );

    out.extend(settle(&mut json));

    assert_eq!(errors_of(&out, "t.jai"), Some(1), "{out:?}");

    let (mut again, out) = start(dir.path(), &store, json!({}));

    assert!(question(&out).is_none());
    assert_eq!(last_status(&settle(&mut again))["indexing"], "all");
}

#[test]
fn the_indexing_setting_decides_without_asking() {
    let dir = project("indexing-setting", FILES);
    let store = TempDir::new("jailsp-indexing-store");
    let (mut json, out) = start(dir.path(), &store, json!({"indexing": "all"}));

    assert!(question(&out).is_none(), "{out:?}");
    let out = settle(&mut json);

    assert_eq!(errors_of(&out, "b.jai"), Some(1), "{out:?}");
    assert_eq!(errors_of(&out, "t.jai"), Some(1));
}

/// A client sends the whole settings section on any change: the user's later choice stands
/// until the `indexing` setting itself changes, and removing it goes back to that choice.
#[test]
fn an_unchanged_setting_leaves_a_later_choice_and_a_removed_one_returns_to_it() {
    let dir = project("indexing-resent", FILES);
    let store = TempDir::new("jailsp-indexing-store");
    let (mut json, _) = start(dir.path(), &store, json!({"indexing": "open"}));
    let configure = |json: &mut JsonSession, indexing: &str| {
        let mut out = send(
            json,
            &json!({"jsonrpc": "2.0", "method": "workspace/didChangeConfiguration",
                "params": {"settings": {"jai": {"indexing": indexing}}}}),
        );

        out.extend(settle(json));
        out
    };

    // A status is sent only when something in it changed, so they accumulate.
    let mut out = settle(&mut json);

    out.extend(send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "jai/setIndexing", "params": {"indexing": "all"}}),
    ));
    out.extend(settle(&mut json));
    out.extend(configure(&mut json, "open"));
    assert_eq!(last_status(&out)["indexing"], "all");
    out.extend(configure(&mut json, "programs"));
    assert_eq!(last_status(&out)["indexing"], "programs");
    out.extend(configure(&mut json, ""));
    assert_eq!(last_status(&out)["indexing"], "all");
}
