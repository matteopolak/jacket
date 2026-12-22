#![cfg(not(target_arch = "wasm32"))]
//! The real server over stdio indexing a program whose compile runs compile-time code for a
//! while: the work-done progress moves forward only, ends, says what runs while the compile is
//! busy, and carries no percentage then.
//! Ours: the work-done progress and `jai/programs` progress while a compile is under way on a worker.
use serde_json::{Value, json};
use test_support::lsp::uri_of;

use super::stdio_undo_clears_error::Server;

/// A program with three `#run`s that each keep the interpreter busy for a second and a half by
/// the clock: compile-time code, which nothing says the length of, for long enough for the
/// progress to be shown (it waits half a second before it begins one) however fast the
/// interpreter is; a count to a fixed number took minutes in an instrumented build. Each prints a
/// stamp, so no stored result of an earlier test run stands in for running them.
fn indexed(initialization: Value) -> (Vec<Value>, Vec<Value>) {
    let dir = test_support::TempDir::new("jailsp-stdio-indexing-progress");
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let mut source = String::from("#import \"Basic\";\n\n");

    for _ in 0..3 {
        source.push_str(&format!(
            "#run {{\n    start := current_time_monotonic();\n    while to_float64_seconds(current_time_monotonic() - start) < 1.5 {{}}\n    print(\"%\\n\", {stamp});\n}};\n\n"
        ));
    }

    source.push_str("main :: () {\n    print(\"hi\\n\");\n}\n");
    std::fs::write(dir.path().join("main.jai"), source).unwrap();

    let server = Server::start();
    let root = uri_of(dir.path());

    server.send(
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "workspaceFolders": [{"uri": root.as_str(), "name": "w"}],
        "initializationOptions": initialization,
        "capabilities": {"window": {"workDoneProgress": true}}}}),
    );
    server.send(json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}));

    let (mut reports, mut statuses) = (Vec::new(), Vec::new());
    let mut ended = false;

    server
        .until(120, |m| {
            if m["method"] == "$/progress" {
                reports.push(m["params"]["value"].clone());
                ended = m["params"]["value"]["kind"] == "end";
            } else if m["method"] == "jai/programs" && !m["params"]["progress"].is_null() {
                statuses.push(m["params"]["progress"].clone());
            }

            ended
        })
        .expect("indexing ended");

    (reports, statuses)
}

#[test]
fn compile_time_code_is_named_and_the_percentage_never_goes_back() {
    let (reports, statuses) = indexed(json!({"indexing": "all", "programStatus": true}));
    let kinds: Vec<&str> = reports.iter().filter_map(|v| v["kind"].as_str()).collect();

    assert_eq!(kinds.first(), Some(&"begin"), "{reports:?}");
    assert_eq!(kinds.last(), Some(&"end"), "{reports:?}");

    let percentages: Vec<u64> = reports
        .iter()
        .filter_map(|v| v["percentage"].as_u64())
        .collect();

    assert!(
        percentages.windows(2).all(|w| w[0] <= w[1]),
        "never goes back: {percentages:?}"
    );
    assert!(percentages.iter().all(|p| *p <= 100), "{percentages:?}");

    // While the `#run` executes the bar cannot be measured: the message says what runs and no
    // percentage is shown, instead of one parked at 0%.
    let running: Vec<&Value> = reports
        .iter()
        .filter(|v| {
            v["message"]
                .as_str()
                .is_some_and(|m| m.starts_with("running #run") && m.contains("(main.jai:"))
        })
        .collect();

    assert!(!running.is_empty(), "a report names the run: {reports:?}");
    assert!(
        running.iter().all(|v| v["percentage"].is_null()),
        "no percentage while compile-time code runs: {running:?}"
    );
    assert!(
        reports.iter().all(|v| v["percentage"].as_u64() != Some(0)),
        "no report sits at 0%: {reports:?}"
    );

    // Reports are no more than ten a second: a few seconds of work cannot have sent more
    // than a few dozen.
    assert!(reports.len() <= 100, "{} reports", reports.len());

    // `jai/programs` says the same.
    assert!(
        statuses
            .iter()
            .any(|s| s["message"].as_str().is_some_and(|m| m.contains("#run"))),
        "{statuses:?}"
    );
    let status_percentages: Vec<u64> = statuses
        .iter()
        .filter_map(|s| s["percentage"].as_u64())
        .collect();

    assert!(
        status_percentages.windows(2).all(|w| w[0] <= w[1]),
        "{status_percentages:?}"
    );
}
