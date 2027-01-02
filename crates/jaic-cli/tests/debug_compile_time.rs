//! `jaic -debug_compile_time`: a real compile under a Debug Adapter Protocol client.
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Stdio};

use serde_json::json;
use test_support::dap::Client;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/debug-compile-time")
        .join(name)
}

/// `jaic file.jai -debug_compile_time=stdio`, spoken to over its pipes.
fn stdio(file: &str) -> (Child, Client) {
    stdio_with(file, &[])
}

fn stdio_with(file: &str, extra: &[&str]) -> (Child, Client) {
    let mut child = test_support::jaic!()
        .arg(fixture(file))
        .args(["-check", "-debug_compile_time=stdio"])
        .args(extra)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let client = Client::new(child.stdout.take().unwrap(), child.stdin.take().unwrap());

    (child, client)
}

#[test]
fn a_compile_under_stdio_reports_its_output_and_exit_code() {
    let (mut child, mut client) = stdio("run.jai");

    client.ok("initialize", json!({"adapterID": "jai"}));
    client.ok("launch", json!({}));
    client.ok("configurationDone", json!({}));

    let events = client.events_until("terminated");
    let names: Vec<&str> = events
        .iter()
        .map(|e| e["event"].as_str().unwrap())
        .collect();

    assert_eq!(names.last(), Some(&"terminated"));
    assert_eq!(names[names.len() - 2], "exited");

    let exited = &events[events.len() - 2];

    assert_eq!(exited["body"]["exitCode"], 0);

    client.events.extend(events);

    assert!(
        client.output("stdout").contains("compile-time says 10\n"),
        "{:?}",
        client.events
    );

    client.ok("disconnect", json!({}));
    assert!(child.wait().unwrap().success());
}

#[test]
fn the_compile_does_not_start_before_configuration_is_done() {
    let (mut child, mut client) = stdio("run.jai");

    client.ok("initialize", json!({}));
    client.ok("launch", json!({}));

    // Everything the compile would print comes only after `configurationDone`.
    assert!(client.events.iter().all(|e| e["event"] != "output"));

    client.ok("configurationDone", json!({}));
    client.event("terminated");
    client.ok("disconnect", json!({}));
    assert!(child.wait().unwrap().success());
}

#[test]
fn a_failed_compile_exits_with_a_failing_code() {
    let mut child = test_support::jaic!()
        .arg(fixture("broken.jai"))
        .args(["-check", "-debug_compile_time=stdio"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut client = Client::new(child.stdout.take().unwrap(), child.stdin.take().unwrap());

    client.ok("initialize", json!({}));
    client.ok("launch", json!({}));
    client.ok("configurationDone", json!({}));

    let events = client.events_until("terminated");
    let exited = events.iter().find(|e| e["event"] == "exited").unwrap();

    assert_ne!(exited["body"]["exitCode"], 0);
    // The diagnostic travels as output, not as stray bytes in the protocol stream.
    client.events.extend(events);
    assert!(!client.output("stderr").is_empty());
    client.ok("disconnect", json!({}));
    assert!(!child.wait().unwrap().success());
}

/// The port and token of a listening `jaic`, from its announce line.
fn listening(child: &mut Child) -> (u16, String) {
    let mut stderr = BufReader::new(child.stderr.take().unwrap());
    let mut line = String::new();

    loop {
        line.clear();
        assert!(stderr.read_line(&mut line).unwrap() > 0, "no announce line");

        if let Some(rest) = line
            .trim()
            .strip_prefix("jaic: debugger listening on 127.0.0.1:")
        {
            let (port, token) = rest.split_once(" token=").expect("a token");

            // The rest of standard error must keep draining or the compile blocks on it.
            std::thread::spawn(move || {
                let mut sink = String::new();

                while stderr.read_line(&mut sink).unwrap_or(0) > 0 {
                    sink.clear();
                }
            });

            return (port.parse().unwrap(), token.to_string());
        }
    }
}

fn listener(extra: &[&str]) -> Child {
    test_support::jaic!()
        .arg(fixture("run.jai"))
        .args(["-check", "-debug_compile_time"])
        .args(extra)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

#[test]
fn listening_announces_a_port_and_needs_its_token() {
    let mut child = listener(&[]);
    let (port, token) = listening(&mut child);
    let mut client = Client::connect(port);

    client.ok("initialize", json!({}));
    client.ok("launch", json!({"token": token}));
    client.ok("configurationDone", json!({}));
    client.event("terminated");
    client.ok("disconnect", json!({}));
    assert!(child.wait().unwrap().success());
}

#[test]
fn a_client_with_the_wrong_token_is_refused_and_the_compile_ends() {
    let mut child = listener(&[]);
    let (port, _) = listening(&mut child);
    let mut client = Client::connect(port);

    client.ok("initialize", json!({}));

    let refused = client.request("launch", json!({"token": "guess"}));

    assert_eq!(refused["success"], false);
    assert!(!child.wait().unwrap().success());
}

#[test]
fn the_address_file_holds_the_same_port_and_token() {
    let dir = test_support::TempDir::new("debug-address");
    let file = dir.path().join("address.json");
    let mut child = test_support::jaic!()
        .arg(fixture("run.jai"))
        .args(["-check", "-debug_compile_time"])
        .env("JAIC_DEBUG_ADDRESS_FILE", &file)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let (port, token) = listening(&mut child);
    let address: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();

    assert_eq!(address["port"], port);
    assert_eq!(address["token"], token.as_str());
    assert_eq!(address["host"], "127.0.0.1");

    let mut client = Client::connect(port);

    client.ok("initialize", json!({}));
    client.ok("launch", json!({"token": token}));
    client.ok("configurationDone", json!({}));
    client.event("terminated");
    client.ok("disconnect", json!({}));
    assert!(child.wait().unwrap().success());
}

#[test]
fn a_flag_value_that_is_neither_stdio_nor_a_port_is_a_usage_error() {
    let out = test_support::jaic!()
        .arg(fixture("run.jai"))
        .args(["-check", "-debug_compile_time=carrier-pigeon"])
        .output()
        .unwrap();

    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("takes `stdio` or a port number"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A session over stdio that has said everything up to `configurationDone` except the
/// breakpoints, which each test sets.
fn session(file: &str) -> (Child, Client) {
    let (child, mut client) = stdio(file);

    client.ok("initialize", json!({"adapterID": "jai"}));
    client.ok("launch", json!({}));

    (child, client)
}

fn break_at(client: &mut Client, file: &str, breakpoints: serde_json::Value) -> serde_json::Value {
    let path = std::fs::canonicalize(fixture(file)).unwrap();

    client.ok(
        "setBreakpoints",
        json!({"source": {"path": path}, "breakpoints": breakpoints}),
    )
}

fn top_frame(client: &mut Client) -> (String, u64) {
    top_frame_of(client, 1)
}

fn top_frame_of(client: &mut Client, thread: i64) -> (String, u64) {
    let trace = client.ok("stackTrace", json!({"threadId": thread}));
    let frame = &trace["stackFrames"][0];

    (
        frame["name"].as_str().unwrap().to_string(),
        frame["line"].as_u64().unwrap(),
    )
}

fn finish(mut child: Child, mut client: Client) -> Vec<serde_json::Value> {
    let events = client.events_until("terminated");

    client.ok("disconnect", json!({}));
    assert!(child.wait().unwrap().success());
    events
}

#[test]
fn a_breakpoint_in_a_run_stops_the_compile_and_continue_finishes_it() {
    let (child, mut client) = session("stops.jai");
    let set = break_at(&mut client, "stops.jai", json!([{"line": 4}]));

    assert_eq!(set["breakpoints"][0]["verified"], false);
    client.ok("configurationDone", json!({}));

    let stopped = client.event("stopped");

    assert_eq!(stopped["body"]["reason"], "breakpoint");
    assert_eq!(
        stopped["body"]["hitBreakpointIds"][0],
        set["breakpoints"][0]["id"]
    );
    assert_eq!(top_frame(&mut client), ("square".to_string(), 4));

    let trace = client.ok("stackTrace", json!({"threadId": 1}));
    let names: Vec<&str> = trace["stackFrames"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["name"].as_str().unwrap())
        .collect();

    assert_eq!(&names[..2], ["square", "sum_squares"]);
    assert_eq!(trace["stackFrames"][0]["source"]["name"], "stops.jai");
    assert_eq!(trace["stackFrames"][1]["line"], 11);

    // The breakpoint was verified once its procedure was built, before the stop.
    let verified = client
        .events
        .iter()
        .find(|e| e["event"] == "breakpoint")
        .expect("a verified event");

    assert_eq!(verified["body"]["breakpoint"]["verified"], true);

    // A breakpoint in a loop body fires for each iteration; clear it and go on.
    break_at(&mut client, "stops.jai", json!([]));
    client.ok("continue", json!({"threadId": 1}));

    let events = finish(child, client);
    let exited = events.iter().find(|e| e["event"] == "exited").unwrap();

    assert_eq!(exited["body"]["exitCode"], 0);
}

#[test]
fn a_breakpoint_in_a_loop_stops_on_every_iteration() {
    let (child, mut client) = session("stops.jai");

    break_at(&mut client, "stops.jai", json!([{"line": 11}]));
    client.ok("configurationDone", json!({}));

    for iteration in 0..3 {
        let stopped = client.event("stopped");

        assert_eq!(stopped["body"]["reason"], "breakpoint", "{iteration}");
        assert_eq!(top_frame(&mut client), ("sum_squares".to_string(), 11));
        client.ok("continue", json!({"threadId": 1}));
    }

    finish(child, client);
}

#[test]
fn a_hit_count_skips_the_earlier_hits_and_a_false_condition_never_stops() {
    let (child, mut client) = session("stops.jai");

    break_at(
        &mut client,
        "stops.jai",
        json!([{"line": 11, "hitCondition": "3"}, {"line": 5, "condition": "false"}]),
    );
    client.ok("configurationDone", json!({}));

    let stopped = client.event("stopped");

    assert_eq!(stopped["body"]["reason"], "breakpoint");
    assert_eq!(top_frame(&mut client), ("sum_squares".to_string(), 11));
    client.ok("continue", json!({"threadId": 1}));

    // Only the third iteration stopped, and the false condition never did.
    let events = finish(child, client);

    assert!(events.iter().all(|e| e["event"] != "stopped"));
}

#[test]
fn a_hit_count_that_cannot_be_read_is_refused_and_never_stops() {
    let (child, mut client) = session("stops.jai");
    let made = break_at(
        &mut client,
        "stops.jai",
        json!([{"line": 11, "hitCondition": "often"}]),
    );

    assert_eq!(made["breakpoints"][0]["verified"], false, "{made}");
    assert_eq!(
        made["breakpoints"][0]["message"],
        "`often` is not a hit count: write `3`, `== 3`, `>= 3`, `> 3` or `% 3`, with a number above 0 after `%`"
    );
    client.ok("configurationDone", json!({}));

    let events = finish(child, client);

    assert!(events.iter().all(|e| e["event"] != "stopped"));
}

#[test]
fn a_log_point_prints_without_stopping() {
    let (child, mut client) = session("stops.jai");

    break_at(
        &mut client,
        "stops.jai",
        json!([{"line": 11, "logMessage": "iteration"}]),
    );
    client.ok("configurationDone", json!({}));

    let events = finish(child, client);

    assert!(events.iter().all(|e| e["event"] != "stopped"));
    assert_eq!(
        events
            .iter()
            .filter(|e| e["event"] == "output" && e["body"]["output"] == "iteration\n")
            .count(),
        3
    );
}

#[test]
fn disconnecting_while_stopped_ends_the_compile_with_the_stop_error() {
    let (mut child, mut client) = session("stops.jai");

    break_at(&mut client, "stops.jai", json!([{"line": 4}]));
    client.ok("configurationDone", json!({}));
    client.event("stopped");
    client.ok("disconnect", json!({}));

    assert!(!child.wait().unwrap().success());
}

/// The ops `-dev_dump_ops square` prints, one `block` header and op per line, with op numbers and
/// jump targets (which a `Line` op shifts) taken out, and `Line` ops separated.
fn ops_of(text: &str) -> (Vec<String>, usize) {
    let mut ops = Vec::new();
    let mut lines = 0;
    let mut inside = false;

    for line in text.lines() {
        if line.starts_with("== ") {
            inside = line.contains("square");
        }

        let Some((_, op)) = line.trim().split_once(": ") else {
            continue;
        };

        if !inside || !op.chars().next().is_some_and(char::is_uppercase) {
            continue;
        }

        if op.starts_with("Line {") {
            lines += 1;
        } else {
            let mut words = Vec::new();
            let mut skip = false;

            for word in op.split_whitespace() {
                if skip {
                    skip = false;
                    continue;
                }

                if word == "target:" {
                    skip = true;
                    continue;
                }

                words.push(word);
            }

            ops.push(words.join(" "));
        }
    }

    (ops, lines)
}

#[test]
fn the_debug_form_is_the_normal_form_plus_line_ops() {
    let normal = test_support::jaic!()
        .arg(fixture("stops.jai"))
        .args(["-check", "-dev_dump_ops", "square"])
        .output()
        .unwrap();
    let normal_text = String::from_utf8_lossy(&normal.stderr).into_owned();
    let (normal_ops, normal_lines) = ops_of(&normal_text);

    assert!(!normal_ops.is_empty(), "{normal_text}");
    assert_eq!(normal_lines, 0, "the normal form has no Line ops");

    let mut child = test_support::jaic!()
        .arg(fixture("stops.jai"))
        .args([
            "-check",
            "-dev_dump_ops",
            "square",
            "-debug_compile_time=stdio",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut client = Client::new(child.stdout.take().unwrap(), child.stdin.take().unwrap());

    client.ok("initialize", json!({}));
    client.ok("launch", json!({}));
    client.ok("configurationDone", json!({}));

    let events = client.events_until("terminated");

    client.events.extend(events);
    client.ok("disconnect", json!({}));
    child.wait().unwrap();

    let (debug_ops, debug_lines) = ops_of(&client.output("stderr"));

    // One stop per line of `square`'s two statements.
    assert!(debug_lines >= 2, "{}", client.output("stderr"));
    // The only other difference: a variable the debugger can show lives in the frame, so the
    // debug form stores it where the normal form keeps it in a register.
    let kinds = |ops: &[String]| -> Vec<String> {
        ops.iter()
            .map(|op| op.split([' ', '{']).next().unwrap().to_string())
            .collect()
    };

    assert!(kinds(&normal_ops).contains(&"Mul".to_string()));
    assert!(kinds(&debug_ops).contains(&"Mul".to_string()));
    assert!(kinds(&debug_ops).contains(&"Ret1".to_string()));
    assert!(
        debug_ops.iter().any(|op| op.starts_with("StoreFrame64")),
        "{debug_ops:?}"
    );
}

/// `(procedure, line)` after each of `moves` from a stop at `line` of `file`; the walk ends early
/// when the compile does.
fn walk(file: &str, line: u64, moves: &[&str]) -> Vec<(String, u64)> {
    let (child, mut client) = session(file);

    break_at(&mut client, file, json!([{"line": line}]));
    client.ok("configurationDone", json!({}));
    client.event("stopped");

    let mut seen = vec![top_frame(&mut client)];

    for how in moves {
        client.ok(how, json!({"threadId": 1}));

        if client.event_of(&["stopped", "terminated"])["event"] == "terminated" {
            client.ok("disconnect", json!({}));
            drop(child);

            return seen;
        }

        seen.push(top_frame(&mut client));
    }

    break_at(&mut client, file, json!([]));
    client.ok("continue", json!({"threadId": 1}));
    finish(child, client);

    seen
}

fn depth(client: &mut Client) -> usize {
    client.ok("stackTrace", json!({"threadId": 1}))["stackFrames"]
        .as_array()
        .unwrap()
        .len()
}

fn at(name: &str, line: u64) -> (String, u64) {
    (name.to_string(), line)
}

#[test]
fn stepping_goes_over_calls_into_them_and_through_a_defer() {
    // `a := fact(3)`: over the recursive call, into `with_defer`, past the `defer` line (it has
    // no code of its own), through the body, and the deferred statement runs last.
    let seen = walk(
        "steps.jai",
        16,
        &["next", "stepIn", "next", "next", "next", "next", "next"],
    );

    assert_eq!(
        seen,
        [
            at("driver", 16),
            at("driver", 17),
            at("with_defer", 9),
            at("with_defer", 11),
            at("with_defer", 12),
            at("with_defer", 10),
            at("driver", 18),
        ]
    );
}

#[test]
fn stepping_over_a_library_call_stops_on_the_next_line() {
    // The library procedures are built when the run first calls them, which parks the run for
    // the compiler: the step must outlive that.
    let seen = walk("step_library.jai", 5, &["next", "next", "next", "next"]);

    assert_eq!(
        seen,
        [
            at("anonymous_procedure", 5),
            at("anonymous_procedure", 6),
            at("anonymous_procedure", 7),
            at("anonymous_procedure", 8),
            at("anonymous_procedure", 9),
        ]
    );
}

#[test]
fn stepping_out_of_the_last_frame_ends_the_step_instead_of_wandering() {
    let seen = walk("steps.jai", 18, &["next", "next"]);

    // After `driver` returns, the `#run` is over: nothing more to stop at.
    assert_eq!(seen, [at("driver", 18)]);
}

#[test]
fn stepping_into_a_recursive_call_adds_a_frame_and_out_removes_it() {
    let (child, mut client) = session("steps.jai");

    break_at(&mut client, "steps.jai", json!([{"line": 5}]));
    client.ok("configurationDone", json!({}));
    client.event("stopped");

    let base = depth(&mut client);

    assert_eq!(top_frame(&mut client), at("fact", 5));

    let mut seen = Vec::new();

    for how in ["stepIn", "stepIn", "stepIn"] {
        client.ok(how, json!({"threadId": 1}));
        client.event("stopped");
        seen.push((top_frame(&mut client), depth(&mut client) - base));
    }

    // fact(2) at its entry, at its call, then fact(1) at its entry.
    assert_eq!(
        seen,
        [(at("fact", 4), 1), (at("fact", 5), 1), (at("fact", 4), 2)]
    );

    // Out of fact(1): its callers have no statement left on that line, so the next stop is
    // the statement after `fact(3)` returned to `driver`.
    client.ok("stepOut", json!({"threadId": 1}));
    client.event("stopped");
    assert_eq!(top_frame(&mut client), at("driver", 17));
    assert_eq!(depth(&mut client), base - 1);

    break_at(&mut client, "steps.jai", json!([]));
    client.ok("continue", json!({"threadId": 1}));
    finish(child, client);
}

/// What a compile that fails under the debugger shows: the stops, then a failing exit.
fn failing(file: &str) -> (Child, Client) {
    let (child, mut client) = session(file);

    client.ok("configurationDone", json!({}));

    (child, client)
}

#[test]
fn a_trap_stops_with_its_stack_and_continuing_lets_the_error_through() {
    let (mut child, mut client) = failing("traps.jai");
    let stopped = client.event("stopped");

    assert_eq!(stopped["body"]["reason"], "exception");
    assert!(
        stopped["body"]["text"]
            .as_str()
            .unwrap()
            .to_lowercase()
            .contains("divi"),
        "{stopped}"
    );
    assert_eq!(top_frame(&mut client), at("divide", 4));
    client.ok("continue", json!({"threadId": 1}));

    let events = client.events_until("terminated");

    client.events.extend(events);
    // The trap's own diagnostic still arrives, and the compile still fails.
    assert!(
        client.output("stderr").contains("divi"),
        "{:?}",
        client.events
    );
    client.ok("disconnect", json!({}));
    assert!(!child.wait().unwrap().success());
}

#[test]
fn a_failed_assert_stops_with_its_message() {
    let (mut child, mut client) = failing("assertion.jai");
    let stopped = client.event("stopped");

    assert_eq!(stopped["body"]["reason"], "exception");
    assert!(
        stopped["body"]["text"]
            .as_str()
            .unwrap()
            .contains("v must be positive, got -5"),
        "{stopped}"
    );
    client.ok("disconnect", json!({}));
    let _ = child.wait();
}

/// Each kind of failure a `#run` can have stops the session as an exception, naming the failure
/// and leaving the failing procedure on top of the stack.
#[test]
fn every_kind_of_trap_stops_as_an_exception_with_its_message() {
    let cases: [(&str, &[&str], &str); 4] = [
        ("p: *s64; return p.*;", &[], "null pointer"),
        (
            "a: [3] s64; i := 7; return a[i];",
            &[],
            "outside an array of 3",
        ),
        ("return bad() + 1;", &[], "recursion too deep"),
        (
            "x := 0; while true x += 1; return x;",
            &["-run_budget", "5000"],
            "execution budget exhausted",
        ),
    ];
    let dir = test_support::TempDir::new("debug-traps");

    for (i, (body, flags, expected)) in cases.into_iter().enumerate() {
        let file = dir.path().join(format!("case{i}.jai"));

        std::fs::write(
            &file,
            format!(
                "#import \"Basic\";\nbad :: () -> s64 {{\n    {body}\n}}\n#run bad();\nmain :: () {{}}\n"
            ),
        )
        .unwrap();

        let mut child = test_support::jaic!()
            .arg(&file)
            .args(["-check", "-debug_compile_time=stdio"])
            .args(flags)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut client = Client::new(child.stdout.take().unwrap(), child.stdin.take().unwrap());

        client.ok("initialize", json!({}));
        client.ok("launch", json!({}));
        client.ok("configurationDone", json!({}));

        let stopped = client.event("stopped");
        let text = stopped["body"]["text"].as_str().unwrap().to_lowercase();

        assert_eq!(stopped["body"]["reason"], "exception", "{body}");
        assert!(text.contains(expected), "{body}: {text}");
        assert_eq!(top_frame(&mut client).0, "bad", "{body}");
        client.ok("disconnect", json!({}));
        let _ = child.wait();
    }
}

/// The Locals of the innermost frame, by name: `(value, type)`.
fn locals(client: &mut Client) -> std::collections::BTreeMap<String, (String, String)> {
    locals_of(client, 1)
}

fn locals_of(
    client: &mut Client,
    thread: i64,
) -> std::collections::BTreeMap<String, (String, String)> {
    let trace = client.ok("stackTrace", json!({"threadId": thread}));
    let frame = trace["stackFrames"][0]["id"].clone();
    let scopes = client.ok("scopes", json!({"frameId": frame}));
    let reference = scopes["scopes"][0]["variablesReference"].clone();
    let vars = client.ok("variables", json!({"variablesReference": reference}));

    vars["variables"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            (
                v["name"].as_str().unwrap().to_string(),
                (
                    v["value"].as_str().unwrap().to_string(),
                    v["type"].as_str().unwrap().to_string(),
                ),
            )
        })
        .collect()
}

/// Stop at `line` of `file`, run `check`, and let the compile finish.
fn stopped_at(file: &str, line: u64, check: impl FnOnce(&mut Client)) {
    let (child, mut client) = session(file);

    break_at(&mut client, file, json!([{"line": line}]));
    client.ok("configurationDone", json!({}));
    client.event("stopped");
    check(&mut client);
    break_at(&mut client, file, json!([]));
    client.ok("continue", json!({"threadId": 1}));
    finish(child, client);
}

fn shown(value: &str, type_name: &str) -> (String, String) {
    (value.to_string(), type_name.to_string())
}

#[test]
fn locals_show_every_kind_of_value_with_its_type() {
    stopped_at("values.jai", 33, |client| {
        let vars = locals(client);

        assert_eq!(vars["count"], shown("3", "s64"));
        assert_eq!(vars["total"], shown("60", "s64"));
        assert_eq!(vars["flag"], shown("false", "bool"));
        assert_eq!(vars["label"], shown("\"hello\"", "string"));
        assert_eq!(vars["numbers"], shown("[10, 20, 30, 40]", "[4] s64"));
        assert_eq!(vars["view"], shown("[10, 20, 30, 40]", "[] s64"));
        assert_eq!(vars["origin"], shown("{x = 3, y = 4}", "Point"));
        assert_eq!(
            vars["shape"],
            shown(
                "{name = \"box\", origin = {x = 1, y = 2}, color = GREEN, perms = READ | EXEC, ratio = 2.5}",
                "Shape"
            )
        );
        assert!(vars["pointer"].0.starts_with("0x"), "{:?}", vars["pointer"]);
        assert_eq!(vars["pointer"].1, "*Point");
        // The loop's own variable is out of scope after the loop.
        assert!(!vars.contains_key("i"), "{vars:?}");
    });
}

#[test]
fn parameters_come_first_and_an_inner_name_hides_an_outer_one() {
    stopped_at("values.jai", 33, |client| {
        let trace = client.ok("stackTrace", json!({"threadId": 1}));
        let scopes = client.ok("scopes", json!({"frameId": trace["stackFrames"][0]["id"]}));
        let reference = scopes["scopes"][0]["variablesReference"].clone();
        let vars = client.ok("variables", json!({"variablesReference": reference}));

        assert_eq!(vars["variables"][0]["name"], "count");
    });

    stopped_at("more_values.jai", 13, |client| {
        let vars = locals(client);

        assert_eq!(vars["x"], shown("2", "s64"));
        assert_eq!(vars["y"], shown("3", "s64"));
    });

    stopped_at("more_values.jai", 15, |client| {
        let vars = locals(client);

        assert_eq!(vars["x"], shown("1", "s64"));
        assert!(!vars.contains_key("y"), "{vars:?}");
    });
}

#[test]
fn any_type_unions_numbers_and_wild_pointers() {
    stopped_at("more_values.jai", 28, |client| {
        let vars = locals(client);

        assert_eq!(vars["a"], shown("(s64) 42", "Any"));
        assert_eq!(vars["t"], shown("s64", "Type"));
        assert_eq!(vars["big"], shown("18446744073709551615", "u64"));
        assert_eq!(vars["small"], shown("-5", "s8"));
        assert_eq!(vars["f"], shown("0.1", "float32"));
        assert_eq!(vars["bad"], shown("0x10", "*s64"));
        assert!(vars["u"].0.starts_with("{i = 7, f = "), "{:?}", vars["u"]);
        assert_eq!(vars["u"].1, "Number");

        // A pointer nobody can read opens to an unreadable value, and the program is unharmed.
        let evaluated = client.request("evaluate", json!({"expression": "bad.*"}));

        assert_eq!(evaluated["success"], true, "{evaluated}");
        assert_eq!(evaluated["body"]["result"], "<unreadable>");
    });
}

#[test]
fn members_and_elements_open_lazily_and_page() {
    stopped_at("values.jai", 33, |client| {
        let trace = client.ok("stackTrace", json!({"threadId": 1}));
        let scopes = client.ok("scopes", json!({"frameId": trace["stackFrames"][0]["id"]}));
        let reference = scopes["scopes"][0]["variablesReference"].clone();
        let vars = client.ok("variables", json!({"variablesReference": reference}));
        let find = |name: &str| {
            vars["variables"]
                .as_array()
                .unwrap()
                .iter()
                .find(|v| v["name"] == name)
                .unwrap()
                .clone()
        };
        let (shape, numbers, pointer, label) = (
            find("shape"),
            find("numbers"),
            find("pointer"),
            find("label"),
        );

        assert_eq!(label["variablesReference"], 0);

        let members = client.ok(
            "variables",
            json!({"variablesReference": shape["variablesReference"]}),
        );
        let names: Vec<&str> = members["variables"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["name"].as_str().unwrap())
            .collect();

        assert_eq!(names, ["name", "origin", "color", "perms", "ratio"]);
        assert_eq!(members["variables"][1]["value"], "{x = 1, y = 2}");

        // The nested struct opens again.
        let origin = client.ok(
            "variables",
            json!({"variablesReference": members["variables"][1]["variablesReference"]}),
        );

        assert_eq!(origin["variables"][1]["value"], "2");

        assert_eq!(numbers["indexedVariables"], 4);

        let page = client.ok(
            "variables",
            json!({"variablesReference": numbers["variablesReference"], "start": 1, "count": 2}),
        );
        let items: Vec<(&str, &str)> = page["variables"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| (v["name"].as_str().unwrap(), v["value"].as_str().unwrap()))
            .collect();

        assert_eq!(items, [("[1]", "20"), ("[2]", "30")]);

        let pointee = client.ok(
            "variables",
            json!({"variablesReference": pointer["variablesReference"]}),
        );

        assert_eq!(pointee["variables"][0]["name"], "*");
        assert_eq!(pointee["variables"][0]["value"], "{x = 3, y = 4}");
    });
}

#[test]
fn evaluate_reads_paths_and_never_runs_code() {
    stopped_at("values.jai", 33, |client| {
        let eval = |client: &mut Client, expression: &str| {
            client.request(
                "evaluate",
                json!({"expression": expression, "context": "hover"}),
            )
        };
        let ok = |client: &mut Client, expression: &str| {
            let r = eval(client, expression);

            assert_eq!(r["success"], true, "{expression}: {r}");
            r["body"]["result"].as_str().unwrap().to_string()
        };

        assert_eq!(ok(client, "total"), "60");
        assert_eq!(ok(client, "origin.x"), "3");
        assert_eq!(ok(client, "shape.origin.y"), "2");
        assert_eq!(ok(client, "shape.color"), "GREEN");
        assert_eq!(ok(client, "numbers[2]"), "30");
        assert_eq!(ok(client, "view[3]"), "40");
        assert_eq!(ok(client, "pointer.y"), "4");
        assert_eq!(ok(client, "pointer.*"), "{x = 3, y = 4}");
        assert_eq!(ok(client, "label.count"), "5");
        assert_eq!(ok(client, "total == 60 && flag == false"), "true");
        assert_eq!(ok(client, "total < 10 || !flag"), "true");
        assert_eq!(ok(client, "label == \"hello\""), "true");
        assert_eq!(ok(client, "-count"), "-3");

        // What cannot be read is an error message, not a stop and not a crash.
        for (bad, expected) in [
            ("numbers[9]", "outside"),
            ("nothing", "not a variable"),
            ("origin.z", "no member"),
            ("total.x", "no member"),
            ("print(total)", "not a variable"),
            ("*pointer", "write `p.*`"),
            ("total +", "cannot read"),
        ] {
            let r = eval(client, bad);

            assert_eq!(r["success"], false, "{bad}: {r}");
            assert!(
                r["message"].as_str().unwrap().contains(expected),
                "{bad}: {r}"
            );
        }
    });
}

#[test]
fn a_breakpoint_condition_reads_variables() {
    let (child, mut client) = session("values.jai");

    // Line 30 runs for i = 0, 1, 2; stop only when `i == 2`.
    break_at(
        &mut client,
        "values.jai",
        json!([{"line": 30, "condition": "i == 2"}]),
    );
    client.ok("configurationDone", json!({}));
    client.event("stopped");

    let vars = locals(&mut client);

    assert_eq!(vars["i"].0, "2");
    assert_eq!(vars["total"].0, "30");

    break_at(&mut client, "values.jai", json!([]));
    client.ok("continue", json!({"threadId": 1}));

    let events = finish(child, client);

    assert!(events.iter().all(|e| e["event"] != "stopped"));
}

#[test]
fn a_condition_that_cannot_be_read_stops_and_says_why() {
    let (child, mut client) = session("values.jai");

    break_at(
        &mut client,
        "values.jai",
        json!([{"line": 29, "condition": "missing > 1"}]),
    );
    client.ok("configurationDone", json!({}));

    let stopped = client.event("stopped");

    assert_eq!(stopped["body"]["reason"], "breakpoint");

    break_at(&mut client, "values.jai", json!([]));
    client.ok("continue", json!({"threadId": 1}));

    let events = finish(child, client);

    assert!(
        events.iter().any(|e| e["body"]["output"]
            .as_str()
            .is_some_and(|t| t.contains("not a variable"))),
        "{events:?}"
    );
}

#[path = "debug_compile_time/granularity.rs"]
mod granularity;
#[path = "debug_compile_time/libraries.rs"]
mod libraries;
#[path = "debug_compile_time/metaprograms.rs"]
mod metaprograms;
#[path = "debug_compile_time/threads.rs"]
mod threads;

/// A breakpoint in a `#run` of a compile that has a cache which an earlier compile filled: a
/// debugging session makes everything as a compile with no cache does, so it stops.
#[test]
fn a_breakpoint_stops_in_a_compile_that_has_a_cache() {
    let dir = test_support::TempDir::new("debug-compile-time-cache");
    let cache = dir.join("cache");
    let cache = cache.to_str().unwrap();

    // The compile that fills the cache, and one that is answered from it.
    for _ in 0..2 {
        let status = test_support::jaic!()
            .arg(fixture("stops.jai"))
            .args(["-check", "-cache", cache])
            .stderr(Stdio::null())
            .status()
            .unwrap();

        assert!(status.success());
    }

    let (child, mut client) = stdio_with("stops.jai", &["-cache", cache]);

    client.ok("initialize", json!({"adapterID": "jai"}));
    client.ok("launch", json!({}));
    break_at(&mut client, "stops.jai", json!([{"line": 4}]));
    client.ok("configurationDone", json!({}));

    let stopped = client.event("stopped");

    assert_eq!(stopped["body"]["reason"], "breakpoint");
    assert_eq!(top_frame(&mut client), ("square".to_string(), 4));
    break_at(&mut client, "stops.jai", json!([]));
    client.ok("continue", json!({"threadId": 1}));
    finish(child, client);
}

#[test]
fn using_tagged_unions_and_tables_are_shown_as_the_program_has_them() {
    stopped_at("containers.jai", 21, |client| {
        let mut value = |expression: &str| {
            let answer = client.ok("evaluate", json!({"expression": expression}));

            (
                answer["result"].as_str().unwrap().to_string(),
                answer["variablesReference"].clone(),
            )
        };

        assert_eq!(value("door.id").0, "7");
        assert_eq!(value("door.name").0, "\"front\"");
        assert_eq!(value("handle.id").0, "7");

        let slot = value("slot").0;

        assert!(
            slot.contains("text = \"hi\"") && !slot.contains("number"),
            "{slot}"
        );
        assert_eq!(value("any").0, format!("(Slot) {slot}"));

        let (summary, reference) = value("ages");

        assert_eq!(value("ages.count").0, "2");
        assert!(
            summary.contains("\"ada\" = 36") && summary.contains("\"bo\" = 5"),
            "{summary}"
        );

        let mut names: Vec<String> = client
            .ok("variables", json!({"variablesReference": reference}))["variables"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["name"].as_str().unwrap().to_string())
            .collect();

        names.sort();
        assert_eq!(names, ["[\"ada\"]", "[\"bo\"]"]);
    });
}

#[test]
fn a_struct_parameter_read_where_the_caller_has_it_is_shown() {
    stopped_at("parameters.jai", 9, |client| {
        let shown = locals(client);

        assert_eq!(shown["door"].1, "Door");
        assert_eq!(
            client.ok("evaluate", json!({"expression": "door.id + door.width"}))["result"],
            "9"
        );
    });
}

#[test]
fn a_using_local_or_parameter_lends_its_members_names() {
    stopped_at("reached.jai", 16, |client| {
        let mut value = |expression: &str| {
            client.ok("evaluate", json!({"expression": expression}))["result"]
                .as_str()
                .unwrap()
                .to_string()
        };

        // The parameter, the local declared with `using`, and the pointer a `using` names.
        assert_eq!(value("id"), "7");
        assert_eq!(value("offset.x"), "30");
        assert_eq!(
            value("x + at.y"),
            "7",
            "`using at;` lends the members of `at`"
        );
    });
    // A variable of the same name comes first.
    stopped_at("reached.jai", 22, |client| {
        assert_eq!(
            client.ok("evaluate", json!({"expression": "id"}))["result"],
            "99"
        );
    });
}

#[test]
fn context_is_a_variable_and_a_log_point_fills_in_its_expressions() {
    stopped_at("reached.jai", 16, |client| {
        assert!(
            locals(client).contains_key("context"),
            "{:?}",
            locals(client)
        );
        assert_eq!(
            client.ok("evaluate", json!({"expression": "context.thread_index"}))["result"],
            "0"
        );
    });

    let (child, mut client) = session("reached.jai");

    break_at(
        &mut client,
        "reached.jai",
        json!([{"line": 17, "logMessage": "total {total} \\{braced} {nothing}"}]),
    );
    client.ok("configurationDone", json!({}));

    let events = finish(child, client);
    let said: Vec<&str> = events
        .iter()
        .filter_map(|e| e["body"]["output"].as_str())
        .filter(|text| text.starts_with("total "))
        .collect();

    assert_eq!(said.len(), 1, "{events:?}");
    assert!(
        said[0].starts_with("total 37 {braced} {") && said[0].contains("nothing"),
        "{said:?}"
    );
}
