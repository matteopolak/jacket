//! Stepping by line or by statement, columns, the step budget and a step across a suspension.
use super::*;

/// `(procedure, line, column)` of the innermost frame.
fn place(client: &mut Client) -> (String, u64, u64) {
    let trace = client.ok("stackTrace", json!({"threadId": 1}));
    let top = &trace["stackFrames"][0];

    (
        top["name"].as_str().unwrap().to_string(),
        top["line"].as_u64().unwrap(),
        top["column"].as_u64().unwrap(),
    )
}

fn driver(line: u64, column: u64) -> (String, u64, u64) {
    ("driver".to_string(), line, column)
}

/// Stops at line 7 of `columns.jai` (`a := one(); b := two();`), then does each of `moves`
/// (`(request, arguments)`) and returns the place after every one.
fn walk_columns(
    breakpoint: serde_json::Value,
    moves: &[(&str, serde_json::Value)],
) -> Vec<(String, u64, u64)> {
    let (child, mut client) = session("columns.jai");

    break_at(&mut client, "columns.jai", json!([breakpoint]));
    client.ok("configurationDone", json!({}));
    client.event("stopped");

    let mut seen = vec![place(&mut client)];

    for (how, arguments) in moves {
        let mut arguments = arguments.clone();

        arguments["threadId"] = json!(1);
        client.ok(how, arguments);
        client.event("stopped");
        seen.push(place(&mut client));
    }

    break_at(&mut client, "columns.jai", json!([]));
    client.ok("continue", json!({"threadId": 1}));
    finish(child, client);

    seen
}

#[test]
fn stepping_by_line_skips_the_second_statement_of_a_line() {
    let seen = walk_columns(json!({"line": 7}), &[("next", json!({}))]);

    assert_eq!(seen, [driver(7, 5), driver(8, 5)]);
}

#[test]
fn stepping_by_statement_stops_at_each_statement_of_a_line() {
    let step = json!({"granularity": "statement"});
    let seen = walk_columns(
        json!({"line": 7}),
        &[("next", step.clone()), ("next", step.clone())],
    );

    assert_eq!(seen, [driver(7, 5), driver(7, 17), driver(8, 5)]);
}

#[test]
fn a_statement_step_in_enters_the_call_of_the_first_statement() {
    let step = json!({"granularity": "statement"});
    let seen = walk_columns(
        json!({"line": 7}),
        &[
            ("stepIn", step.clone()),
            ("stepOut", step.clone()),
            ("next", step.clone()),
        ],
    );

    assert_eq!(seen[1].0, "one", "{seen:?}");
    // Out of `one` lands on the next statement of the caller, the second of the line.
    assert_eq!(seen[2], driver(7, 17), "{seen:?}");
    assert_eq!(seen[3], driver(8, 5), "{seen:?}");
}

#[test]
fn an_instruction_step_is_a_statement_step() {
    let seen = walk_columns(
        json!({"line": 7}),
        &[("next", json!({"granularity": "instruction"}))],
    );

    assert_eq!(seen, [driver(7, 5), driver(7, 17)]);
}

#[test]
fn a_breakpoint_with_a_column_stops_at_the_statement_that_starts_there() {
    let (child, mut client) = session("columns.jai");
    let set = break_at(
        &mut client,
        "columns.jai",
        json!([{"line": 7, "column": 17}]),
    );

    assert_eq!(set["breakpoints"][0]["column"], 17);

    client.ok("configurationDone", json!({}));

    let stopped = client.event("stopped");

    assert_eq!(stopped["body"]["reason"], "breakpoint");
    assert_eq!(place(&mut client), driver(7, 17));

    let verified = client.event("breakpoint");

    assert_eq!(verified["body"]["breakpoint"]["column"], 17, "{verified}");

    break_at(&mut client, "columns.jai", json!([]));
    client.ok("continue", json!({"threadId": 1}));
    finish(child, client);
}

#[test]
fn a_line_breakpoint_stops_once_for_a_line_of_two_statements() {
    let (child, mut client) = session("columns.jai");

    break_at(&mut client, "columns.jai", json!([{"line": 7}]));
    client.ok("configurationDone", json!({}));
    client.event("stopped");
    assert_eq!(place(&mut client), driver(7, 5));
    client.ok("continue", json!({"threadId": 1}));

    // Nothing else stops: the line's second statement is the same breakpoint.
    let events = finish(child, client);

    assert!(events.iter().all(|e| e["event"] != "stopped"), "{events:?}");
}

#[test]
fn the_initialize_answer_offers_stepping_granularity() {
    let (mut child, mut client) = stdio("columns.jai");
    let answer = client.request("initialize", json!({"adapterID": "jai"}));

    assert_eq!(answer["body"]["supportsSteppingGranularity"], true);
    client.ok("launch", json!({}));
    client.ok("configurationDone", json!({}));
    client.events_until("terminated");
    client.ok("disconnect", json!({}));
    assert!(child.wait().unwrap().success());
}

/// A file with a loop of `iterations` passes, a breakpoint's worth of statements in each.
fn loop_file(dir: &test_support::TempDir, iterations: u32) -> std::path::PathBuf {
    let file = dir.path().join("loop.jai");

    std::fs::write(
        &file,
        format!(
            "#import \"Basic\";\n\
             spin :: () -> s64 {{\n\
             \x20   total := 0;\n\
             \x20   for 1..{iterations} {{\n\
             \x20       total += 1;\n\
             \x20   }}\n\
             \x20   return total;\n\
             }}\n\
             #run spin();\n\
             main :: () {{}}\n"
        ),
    )
    .unwrap();

    file
}

fn spin_session(file: &std::path::Path, budget: &str) -> (Child, Client) {
    let mut child = test_support::jaic!()
        .arg(file)
        .args(["-check", "-debug_compile_time=stdio", "-run_budget", budget])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut client = Client::new(child.stdout.take().unwrap(), child.stdin.take().unwrap());

    client.ok("initialize", json!({}));
    client.ok("launch", json!({}));
    client.ok(
        "setBreakpoints",
        json!({"source": {"path": jaic::canonicalize(file).unwrap()}, "breakpoints": [{"line": 5}]}),
    );
    client.ok("configurationDone", json!({}));

    (child, client)
}

#[test]
fn stops_are_not_charged_to_the_budget_the_setting_gives() {
    let dir = test_support::TempDir::new("debug-budget");
    let file = loop_file(&dir, 40);
    // About one step per pass: 40 stops fit in 100, and every stop is free.
    let (child, mut client) = spin_session(&file, "100");

    for _ in 0..40 {
        assert_eq!(client.event("stopped")["body"]["reason"], "breakpoint");
        client.ok("continue", json!({"threadId": 1}));
    }

    let events = finish(child, client);

    assert!(events.iter().all(|e| e["event"] != "stopped"), "{events:?}");
}

#[test]
fn a_smaller_budget_ends_the_same_run_as_an_exception() {
    let dir = test_support::TempDir::new("debug-budget-small");
    let file = loop_file(&dir, 40);
    let (mut child, mut client) = spin_session(&file, "10");

    // Breakpoints on the way, then the budget runs out with the stack intact.
    let text = loop {
        let stopped = client.event("stopped");

        if stopped["body"]["reason"] == "exception" {
            break stopped["body"]["text"].as_str().unwrap().to_lowercase();
        }

        client.ok("continue", json!({"threadId": 1}));
    };

    assert!(text.contains("execution budget exhausted"), "{text}");
    client.ok("disconnect", json!({}));
    let _ = child.wait();
}

#[test]
fn a_step_over_the_wait_goes_on_after_the_compiler_stopped_in_a_workspace_run() {
    let (child, mut client) = session("meta.jai");

    break_at(&mut client, "meta.jai", json!([{"line": 21}]));
    client.ok(
        "setBreakpoints",
        json!({"source": {"path": "<added string 1>"}, "breakpoints": [{"line": 1}]}),
    );
    client.ok("configurationDone", json!({}));
    client.event("stopped");

    // The metaprogram is stepped over its wait while the compiler makes the workspace's `#run`,
    // which stops at its own breakpoint underneath the waiting metaprogram.
    let mut at_wait = true;

    while at_wait {
        let frames = frame_names(&mut client);

        if frames[0] == "compute" {
            at_wait = false;
        } else {
            assert_eq!(frames[0], "#run", "{frames:?}");
            client.ok("next", json!({"threadId": 1}));
            client.event("stopped");
        }
    }

    assert_eq!(frame_names(&mut client)[2], "[compiler]");

    // Letting that run finish gives the metaprogram back its step: it ends on the next line.
    client.ok("continue", json!({"threadId": 1}));

    let stopped = client.event("stopped");

    assert_eq!(stopped["body"]["reason"], "step", "{stopped}");

    let trace = client.ok("stackTrace", json!({"threadId": 1}));

    assert_eq!(trace["stackFrames"][0]["name"], "#run");
    assert_eq!(trace["stackFrames"][0]["line"], 22);

    break_at(&mut client, "meta.jai", json!([]));
    client.ok(
        "setBreakpoints",
        json!({"source": {"path": "<added string 1>"}, "breakpoints": []}),
    );
    client.ok("continue", json!({"threadId": 1}));
    finish(child, client);
}

fn frame_names(client: &mut Client) -> Vec<String> {
    let trace = client.ok("stackTrace", json!({"threadId": 1}));

    trace["stackFrames"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["name"].as_str().unwrap().to_string())
        .collect()
}
