//! `jacket build --debug-meta`: the build script's compile-time code waits for a debugger.
use std::process::{Command, Stdio};

use serde_json::json;
use test_support::TempDir;
use test_support::dap::Client;

const SCRIPT: &str = "#run {\n    marker := 7;\n    marker += 1;\n}\n\nmain :: () {}\n";

#[test]
fn a_build_script_stops_at_a_breakpoint_and_the_build_finishes_after_it() {
    let jacket = std::path::PathBuf::from(env!("CARGO_BIN_EXE_jacket"));
    let _ = test_support::toolchain::paired_jaic(&jacket);
    let root = TempDir::new("debug-meta");

    std::fs::write(root.join("build.jai"), SCRIPT).unwrap();

    let mut child = Command::new(&jacket)
        .current_dir(&root)
        .args(["build", "--debug-meta=stdio", "-quiet"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut client = Client::new(child.stdout.take().unwrap(), child.stdin.take().unwrap());

    client.ok("initialize", json!({"adapterID": "jai"}));
    client.ok("launch", json!({}));

    let script = std::fs::canonicalize(root.join("build.jai")).unwrap();

    client.ok(
        "setBreakpoints",
        json!({"source": {"path": script}, "breakpoints": [{"line": 3}]}),
    );
    client.ok("configurationDone", json!({}));

    let stopped = client.event("stopped");

    assert_eq!(stopped["body"]["reason"], "breakpoint");

    let trace = client.ok("stackTrace", json!({"threadId": 1}));

    assert_eq!(trace["stackFrames"][0]["line"], 3);
    assert_eq!(trace["stackFrames"][0]["name"], "#run");

    let scopes = client.ok("scopes", json!({"frameId": trace["stackFrames"][0]["id"]}));
    let reference = scopes["scopes"][0]["variablesReference"].clone();
    let vars = client.ok("variables", json!({"variablesReference": reference}));

    assert_eq!(vars["variables"][0]["name"], "marker");
    assert_eq!(vars["variables"][0]["value"], "7");

    client.ok(
        "setBreakpoints",
        json!({"source": {"path": script}, "breakpoints": []}),
    );
    client.ok("continue", json!({"threadId": 1}));
    client.events_until("terminated");
    client.ok("disconnect", json!({}));

    assert!(child.wait().unwrap().success());
}

/// Reads `output` events until one says the build has finished.
fn wait_for_the_build_to_finish(client: &mut Client) {
    loop {
        let event = client.event("output");

        if event["body"]["output"]
            .as_str()
            .is_some_and(|text| text.contains("waiting for a .jai file to change"))
        {
            return;
        }
    }
}

#[test]
fn a_watching_session_stops_at_the_moved_breakpoint_in_each_build() {
    let jacket = std::path::PathBuf::from(env!("CARGO_BIN_EXE_jacket"));
    let _ = test_support::toolchain::paired_jaic(&jacket);
    let root = TempDir::new("debug-meta-watch");

    std::fs::write(root.join("build.jai"), SCRIPT).unwrap();

    let mut child = Command::new(&jacket)
        .current_dir(&root)
        .args(["watch", "--debug-meta", "-quiet"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut client = Client::new(child.stdout.take().unwrap(), child.stdin.take().unwrap());

    client.ok("initialize", json!({"adapterID": "jai"}));
    client.ok("launch", json!({}));

    let script = std::fs::canonicalize(root.join("build.jai")).unwrap();
    let set = client.ok(
        "setBreakpoints",
        json!({"source": {"path": script}, "breakpoints": [{"line": 3}]}),
    );
    let id = set["breakpoints"][0]["id"].clone();

    client.ok("configurationDone", json!({}));

    let stopped = client.event("stopped");

    assert_eq!(stopped["body"]["reason"], "breakpoint");

    let trace = client.ok("stackTrace", json!({"threadId": 1}));

    assert_eq!(trace["stackFrames"][0]["line"], 3);
    client.ok("continue", json!({"threadId": 1}));
    wait_for_the_build_to_finish(&mut client);

    // The edit moves the statement down a line; the editor moves the breakpoint with it.
    let moved = client.ok(
        "setBreakpoints",
        json!({"source": {"path": script}, "breakpoints": [{"line": 4}]}),
    );

    assert_eq!(
        moved["breakpoints"][0]["id"], id,
        "the breakpoint keeps its id"
    );
    std::fs::write(root.join("build.jai"), format!("// edited\n{SCRIPT}")).unwrap();

    let stopped = client.event("stopped");

    assert_eq!(stopped["body"]["reason"], "breakpoint");

    let trace = client.ok("stackTrace", json!({"threadId": 1}));

    assert_eq!(trace["stackFrames"][0]["line"], 4);
    client.ok("continue", json!({"threadId": 1}));
    wait_for_the_build_to_finish(&mut client);

    // Another edit; the client says nothing, the breakpoint is still there.
    std::fs::write(
        root.join("build.jai"),
        format!("// edited\n{}", SCRIPT.replace("+= 1", "+= 2")),
    )
    .unwrap();

    let stopped = client.event("stopped");

    assert_eq!(stopped["body"]["reason"], "breakpoint");

    let trace = client.ok("stackTrace", json!({"threadId": 1}));

    assert_eq!(trace["stackFrames"][0]["line"], 4);

    let verified = client
        .events
        .iter()
        .filter(|e| e["event"] == "breakpoint" && e["body"]["breakpoint"]["id"] == id)
        .count();

    assert!(
        verified >= 1,
        "the client hears about breakpoint {id} again"
    );
    client.ok("continue", json!({"threadId": 1}));
    wait_for_the_build_to_finish(&mut client);
    client.ok("disconnect", json!({}));

    assert!(child.wait().unwrap().success());
}
