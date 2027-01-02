//! The work-done progress a client shows while the workspace is indexed: begin, reports that
//! only move forward, end.
use std::time::Duration;

use jai_language_server::{JsonSession, Limits};
use serde_json::{Value, json};
use test_support::lsp::{environment, project, uri_of};

fn messages(json: &mut JsonSession, message: &Value) -> Vec<Value> {
    json.handle_json(&message.to_string())
        .unwrap()
        .iter()
        .map(|m| serde_json::from_str(m).unwrap())
        .collect()
}

/// Runs the transport's idle loop (progress, then one piece of background work) to the end,
/// answering the client side of the token handshake, and returns the `$/progress` values.
fn progress_values(files: &[(&str, &str)]) -> Vec<Value> {
    progress_values_after(files, Duration::ZERO)
}

/// As `progress_values`, with progress shown only for work that runs past `delay`.
fn progress_values_after(files: &[(&str, &str)], delay: Duration) -> Vec<Value> {
    let dir = project("progress", files);
    let mut json = JsonSession::new(Limits::default(), environment());

    json.set_progress_delay(delay);
    let root = uri_of(dir.path());

    messages(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "capabilities": {"window": {"workDoneProgress": true}},
            "workspaceFolders": [{"uri": root.as_str(), "name": "w"}]}}),
    );
    messages(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );
    let mut values = Vec::new();

    for _ in 0..200 {
        let working = !json.indexing_finished();
        let (awaiting, out) = json.indexing_progress().unwrap();

        for message in out {
            let message: Value = serde_json::from_str(&message).unwrap();

            if message["method"] == "window/workDoneProgress/create" {
                messages(
                    &mut json,
                    &json!({"jsonrpc": "2.0", "id": message["id"], "result": null}),
                );
            } else if message["method"] == "$/progress" {
                // The end goes out when, and only when, indexing is finished.
                if message["params"]["value"]["kind"] == "end" {
                    assert!(!working, "an end before indexing is finished: {values:?}");
                }

                values.push(message["params"]["value"].clone());
            }
        }

        if awaiting {
            // The transport serves input only until the client acknowledges the token.
            continue;
        }

        if !working {
            let began = values.iter().any(|v| v["kind"] == "begin");
            let ended = values.last().is_some_and(|v| v["kind"] == "end");

            assert!(
                ended || !began,
                "indexing finished without an end: {values:?}"
            );

            break;
        }

        if json.has_background_work() {
            json.background_work().unwrap();
        }
    }

    values
}

#[test]
fn progress_counts_entries_and_never_goes_back() {
    let values = progress_values(&[
        (
            "jacket.toml",
            "[project]\nentry = [\"a.jai\", \"b.jai\", \"c.jai\"]\n",
        ),
        (
            "a.jai",
            "#import \"Basic\";\na :: () { print(\"%\\n\", 1); }\nmain :: () { a(); }\n",
        ),
        (
            "b.jai",
            "#import \"Basic\";\nb :: () { print(\"%\\n\", 1); }\nmain :: () { b(); }\n",
        ),
        (
            "c.jai",
            "#import \"Basic\";\nc :: () { print(\"%\\n\", 1); }\nmain :: () { c(); }\n",
        ),
    ]);

    assert_eq!(
        values.first().map(|v| v["kind"].clone()),
        Some(json!("begin"))
    );
    assert_eq!(values.last().map(|v| v["kind"].clone()), Some(json!("end")));
    let reports: Vec<&Value> = values.iter().filter(|v| v["kind"] != "end").collect();
    let percentages: Vec<u64> = reports
        .iter()
        .map(|v| v["percentage"].as_u64().unwrap_or(0))
        .collect();

    assert!(
        percentages[0] < 100,
        "begin is not already done: {values:?}"
    );
    assert!(
        percentages.windows(2).all(|w| w[0] <= w[1]),
        "never goes back: {percentages:?}"
    );
    assert!(
        percentages.last().unwrap() > &50 && percentages.len() > 3,
        "advances through the entries: {percentages:?}"
    );
    assert!(percentages.iter().all(|p| *p <= 100));
    let texts: Vec<&str> = reports
        .iter()
        .filter_map(|v| v["message"].as_str())
        .collect();

    assert!(
        texts.iter().any(|m| {
            m.rsplit_once("(program ")
                .and_then(|(_, rest)| rest.strip_suffix(')'))
                .and_then(|counts| counts.split_once('/'))
                .is_some_and(|(a, b)| a.parse::<u32>().is_ok() && b.parse::<u32>().is_ok())
        }),
        "messages end with the program, `(program 2/3)`: {texts:?}"
    );
}

#[test]
fn no_progress_is_created_for_a_client_that_does_not_show_it() {
    let dir = project("progress_off", &[("a.jai", "main :: () {}\n")]);
    let mut json = JsonSession::new(Limits::default(), environment());

    messages(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "capabilities": {"window": {"workDoneProgress": false}},
            "workspaceFolders": [{"uri": uri_of(dir.path()).as_str(), "name": "w"}]}}),
    );
    messages(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );

    for _ in 0..200 {
        let working = !json.indexing_finished();
        let (awaiting, out) = json.indexing_progress().unwrap();

        assert!(!awaiting && out.is_empty(), "{out:?}");

        if !working {
            return;
        }

        if json.has_background_work() {
            json.background_work().unwrap();
        }
    }
}

const THREE_ENTRIES: [(&str, &str); 4] = [
    (
        "jacket.toml",
        "[project]\nentry = [\"a.jai\", \"b.jai\", \"c.jai\"]\n",
    ),
    ("a.jai", "a :: () {}\nmain :: () { a(); }\n"),
    ("b.jai", "b :: () {}\nmain :: () { b(); }\n"),
    ("c.jai", "c :: () {}\nmain :: () { c(); }\n"),
];

#[test]
fn quick_work_sends_no_progress() {
    // A delay far past what indexing three small entries takes.
    let values = progress_values_after(&THREE_ENTRIES, Duration::from_secs(60));

    assert!(values.is_empty(), "{values:?}");
}

#[test]
fn long_work_begins_reports_and_ends() {
    let values = progress_values(&THREE_ENTRIES);
    let kinds: Vec<&str> = values.iter().filter_map(|v| v["kind"].as_str()).collect();

    assert_eq!(kinds.first(), Some(&"begin"), "{kinds:?}");
    assert!(kinds.contains(&"report"), "{kinds:?}");
    assert_eq!(kinds.last(), Some(&"end"), "{kinds:?}");
}

#[test]
fn every_begin_has_an_end() {
    // Whether the work outlasts a millisecond is the machine's to say.
    for (delay, expected) in [
        (Duration::ZERO, Some(1)),
        (Duration::from_millis(1), None),
        (Duration::from_secs(60), Some(0)),
    ] {
        let values = progress_values_after(&THREE_ENTRIES, delay);
        let begins = values.iter().filter(|v| v["kind"] == "begin").count();
        let ends = values.iter().filter(|v| v["kind"] == "end").count();

        assert_eq!(begins, ends, "delay {delay:?}: {values:?}");

        if let Some(expected) = expected {
            assert_eq!(begins, expected, "delay {delay:?}: {values:?}");
        }
    }
}

#[test]
fn the_end_arrives_once_indexing_is_finished_and_not_before() {
    // `progress_values` asserts it at every step: an end only when `indexing_finished` is true,
    // and one whenever a begin was sent.
    let values = progress_values(&[
        ("jacket.toml", "[project]\nentry = [\"a.jai\", \"b.jai\"]\n"),
        ("a.jai", "main :: () {}\n"),
        ("b.jai", "main :: () {}\n"),
    ]);

    assert_eq!(values.last().map(|v| v["kind"].clone()), Some(json!("end")));
    assert_eq!(values.iter().filter(|v| v["kind"] == "end").count(), 1);
}
