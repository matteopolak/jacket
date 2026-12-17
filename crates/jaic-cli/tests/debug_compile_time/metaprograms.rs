//! Compile-time debugging of metaprograms, workspaces, generated code and cross builds.
use super::*;

/// `(name, line)` of every frame of the stopped stack, innermost first.
fn stack(client: &mut Client) -> Vec<(String, u64)> {
    let trace = client.ok("stackTrace", json!({"threadId": 1}));

    trace["stackFrames"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["name"].as_str().unwrap().to_string(),
                f["line"].as_u64().unwrap(),
            )
        })
        .collect()
}

fn named(name: &str, line: u64) -> (String, u64) {
    (name.to_string(), line)
}

#[test]
fn a_metaprogram_stops_in_its_message_handler_and_shows_the_message() {
    let (child, mut client) = session("meta.jai");

    break_at(&mut client, "meta.jai", json!([{"line": 8}]));
    client.ok("configurationDone", json!({}));

    let mut stops = 0;

    loop {
        let event = client.event_of(&["stopped", "terminated"]);

        if event["event"] == "terminated" {
            break;
        }

        stops += 1;

        let frames = stack(&mut client);

        // The handler, then the `#run` block that called it, on its `handle` line.
        assert_eq!(frames[0], named("handle", 8), "{frames:?}");
        assert_eq!(frames[1], named("#run", 22), "{frames:?}");

        // `seen` counts the messages so far.
        let count = client.request("evaluate", json!({"expression": "count"}));

        assert_eq!(count["body"]["result"], stops.to_string());

        // The caller's frame has the message in scope.
        let trace = client.ok("stackTrace", json!({"threadId": 1}));
        let scopes = client.ok("scopes", json!({"frameId": trace["stackFrames"][1]["id"]}));
        let reference = scopes["scopes"][0]["variablesReference"].clone();
        let vars = client.ok("variables", json!({"variablesReference": reference}));
        let names: Vec<&str> = vars["variables"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["name"].as_str().unwrap())
            .collect();

        assert!(names.contains(&"message"), "{names:?}");

        client.ok("continue", json!({"threadId": 1}));
    }

    assert!(stops >= 3, "a compile sends several messages: {stops}");
    client.ok("disconnect", json!({}));
    drop(child);
}

#[test]
fn a_run_in_a_workspace_stops_under_a_compiler_frame_over_the_metaprogram() {
    let (child, mut client) = session("meta.jai");
    let path = "<added string 1>";

    client.ok(
        "setBreakpoints",
        json!({"source": {"path": path}, "breakpoints": [{"line": 1}]}),
    );
    client.ok("configurationDone", json!({}));
    client.event("stopped");

    let frames = stack(&mut client);

    assert_eq!(frames[0].0, "compute", "{frames:?}");
    assert_eq!(frames[1].0, "#run", "{frames:?}");
    // The metaprogram waits underneath, at the call that is waiting for the compiler.
    assert_eq!(frames[2].0, "[compiler]", "{frames:?}");
    assert_eq!(frames[3], named("#run", 21), "{frames:?}");

    let trace = client.ok("stackTrace", json!({"threadId": 1}));

    assert_eq!(trace["stackFrames"][2]["presentationHint"], "subtle");

    // The text has no file: the client reads it through the frame's reference.
    let source = &trace["stackFrames"][0]["source"];
    let text = client.ok(
        "source",
        json!({"source": source, "sourceReference": source["sourceReference"]}),
    );

    assert!(
        text["content"].as_str().unwrap().contains("compute :: ()"),
        "{text}"
    );

    // The parked frames show their lines but have no variables to read.
    let parked = client.ok("scopes", json!({"frameId": trace["stackFrames"][3]["id"]}));

    assert_eq!(parked["scopes"], json!([]));

    // Over `compute`'s only statement and out: back in the compiler, the compile goes on.
    break_at(&mut client, "meta.jai", json!([]));
    client.ok(
        "setBreakpoints",
        json!({"source": {"path": path}, "breakpoints": []}),
    );
    client.ok("continue", json!({"threadId": 1}));

    finish(child, client);
}

#[test]
fn text_made_by_insert_is_a_source_with_its_own_lines_to_stop_in() {
    let (child, mut client) = session("insert.jai");
    // The generated text is named after the file that inserted it.
    let label = format!(
        "<#insert at {}>",
        std::fs::canonicalize(fixture("insert.jai"))
            .unwrap()
            .display()
    );

    client.ok(
        "setBreakpoints",
        json!({"source": {"path": label}, "breakpoints": [{"line": 2}]}),
    );
    client.ok("configurationDone", json!({}));
    client.event("stopped");

    let trace = client.ok("stackTrace", json!({"threadId": 1}));
    let top = &trace["stackFrames"][0];

    assert_eq!(top["name"], "triple");
    assert_eq!(top["line"], 2);

    // The frame's source is the generated text, shown line by line.
    let text = client.ok(
        "source",
        json!({"source": top["source"], "sourceReference": top["source"]["sourceReference"]}),
    );
    let content = text["content"].as_str().unwrap();

    assert_eq!(
        content.lines().nth(1),
        Some("    scaled := x * 3;"),
        "{content}"
    );
    assert_eq!(locals(&mut client)["x"], shown("14", "s64"));

    // A step goes on to the next generated line.
    client.ok("next", json!({"threadId": 1}));
    client.event("stopped");

    assert_eq!(top_frame(&mut client), ("triple".to_string(), 3));
    assert_eq!(locals(&mut client)["scaled"], shown("42", "s64"));

    client.ok(
        "setBreakpoints",
        json!({"source": {"path": label}, "breakpoints": []}),
    );
    client.ok("continue", json!({"threadId": 1}));
    finish(child, client);
}

#[test]
fn stepping_over_the_wait_for_a_message_stops_at_the_next_line() {
    let (child, mut client) = session("meta.jai");

    break_at(&mut client, "meta.jai", json!([{"line": 21}]));
    client.ok("configurationDone", json!({}));
    client.event("stopped");

    assert_eq!(stack(&mut client)[0], named("#run", 21));
    client.ok("next", json!({"threadId": 1}));
    client.event("stopped");

    // The compiler produced a message while the metaprogram was stepped over its wait.
    assert_eq!(stack(&mut client)[0], named("#run", 22));
    assert!(locals(&mut client).contains_key("message"));

    break_at(&mut client, "meta.jai", json!([]));
    client.ok("continue", json!({"threadId": 1}));
    finish(child, client);
}

#[test]
fn a_breakpoint_in_a_polymorph_stops_once_per_instance_with_its_types() {
    let (child, mut client) = session("poly.jai");

    break_at(&mut client, "poly.jai", json!([{"line": 3}]));
    client.ok("configurationDone", json!({}));

    let mut seen = Vec::new();

    for _ in 0..3 {
        client.event("stopped");
        seen.push(locals(&mut client)["doubled"].clone());
        client.ok("continue", json!({"threadId": 1}));
    }

    assert_eq!(
        seen,
        [
            shown("42", "s64"),
            shown("3.0", "float32"),
            shown("200", "u8")
        ]
    );

    finish(child, client);
}

#[test]
fn a_unit_store_is_refused_because_it_would_skip_the_runs_to_stop_in() {
    let out = Command::new(env!("CARGO_BIN_EXE_jaic"))
        .arg(fixture("stops.jai"))
        .args(["-debug_compile_time=stdio", "-dev_unit_store"])
        .arg(std::env::temp_dir().join("jaic-debug-store"))
        .stdin(Stdio::null())
        .output()
        .unwrap();

    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("cannot be used together"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn a_cross_build_runs_its_code_in_the_host_twin_and_stops_in_it() {
    let (child, mut client) = stdio_with("values.jai", &["-os", "windows"]);

    client.ok("initialize", json!({"adapterID": "jai"}));
    client.ok("launch", json!({}));
    break_at(&mut client, "values.jai", json!([{"line": 33}]));
    client.ok("configurationDone", json!({}));
    client.event("stopped");

    // Variables are read through the twin's layouts, which are the host's.
    let vars = locals(&mut client);

    assert_eq!(vars["total"], shown("60", "s64"));
    assert_eq!(vars["origin"], shown("{x = 3, y = 4}", "Point"));

    break_at(&mut client, "values.jai", json!([]));
    client.ok("continue", json!({"threadId": 1}));
    finish(child, client);
}
