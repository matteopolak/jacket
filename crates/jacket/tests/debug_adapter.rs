//! `jacket debug` against the `lldb-dap` of the machine, which these tests need: they fail with
//! the install command when there is none.
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use test_support::dap::Client;
use test_support::{TempDir, toolchain};

/// `total` is 0, 1, 3 and then 6 on line 6, which `add` passes three times.
const PROGRAM: &str = r#"#import "Basic";

add :: (total: int, n: int) -> int {
    print("adding %\n", n);

    sum := total + n;
    return sum;
}

main :: () {
    total := 0;

    for 1..3 total = add(total, it);

    print("total %\n", total);
    exit(3);
}
"#;

/// A trap of the processor, not a check of the language.
const TRAP: &str = r#"#import "Basic";

stop_here :: () {
    debug_break();
}

main :: () {
    stop_here();
}
"#;

struct Debugger {
    client: Client,
    jacket: Child,
    source: String,
}

fn project(name: &str, program: &str) -> TempDir {
    let temp = TempDir::new(name);

    temp.write("jacket.toml", "[project]\nentry = \"main.jai\"\n");
    temp.write("main.jai", program);
    temp
}

impl Debugger {
    /// `jacket debug` in `temp`, initialized.
    fn start(temp: &TempDir) -> Self {
        Self::start_with(temp, &[])
    }

    /// As [`Debugger::start`], with options of `jacket debug`.
    fn start_with(temp: &TempDir, options: &[&str]) -> Self {
        if let Err(missing) = jaic_debug::native::lldb_dap::find() {
            panic!("{missing}");
        }

        let jacket = Path::new(env!("CARGO_BIN_EXE_jacket"));
        let _ = toolchain::paired_jaic(jacket);
        let mut jacket = Command::new(jacket)
            .arg("debug")
            .args(options)
            .current_dir(temp.path())
            .env("JAIC_STDLIB", test_support::repo::stdlib())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("start jacket");
        let mut client = Client::new(
            jacket.stdout.take().expect("piped"),
            jacket.stdin.take().expect("piped"),
        );
        let capabilities = client.ok("initialize", json!({"adapterID": "jai"}));

        assert_eq!(capabilities["supportsConditionalBreakpoints"], true);
        assert_eq!(capabilities["supportsSetVariable"], false);
        // Restarting is a new launch, which builds again.
        assert_ne!(capabilities["supportsRestartRequest"], true);
        assert_eq!(capabilities["exceptionBreakpointFilters"], json!([]));

        Self {
            client,
            jacket,
            source: temp.path().join("main.jai").display().to_string(),
        }
    }

    /// Launches the program with `breakpoints` set in `main.jai`, and lets it run.
    fn launch(&mut self, breakpoints: Value) {
        self.client.send("launch", json!({}));
        self.client.event("initialized");

        let set = self.client.ok(
            "setBreakpoints",
            json!({"source": {"path": self.source}, "breakpoints": breakpoints}),
        );

        for breakpoint in set["breakpoints"].as_array().expect("breakpoints") {
            assert_eq!(breakpoint["verified"], true, "{set}");
        }

        self.client.ok("configurationDone", json!({}));
    }

    /// The thread of the next stop, and why it stopped.
    fn stopped(&mut self) -> (Value, String) {
        let stop = self.client.event("stopped");

        (
            stop["body"]["threadId"].clone(),
            stop["body"]["reason"].as_str().unwrap_or("").to_string(),
        )
    }

    /// The innermost frame: its identifier, procedure and line.
    fn frame(&mut self, thread: &Value) -> (Value, String, u64) {
        let stack = self.client.ok("stackTrace", json!({"threadId": thread}));
        let frame = &stack["stackFrames"][0];

        (
            frame["id"].clone(),
            frame["name"].as_str().unwrap_or("").to_string(),
            frame["line"].as_u64().unwrap_or(0),
        )
    }

    fn evaluate(&mut self, frame: &Value, expression: &str) -> String {
        let body = self.client.ok(
            "evaluate",
            json!({"expression": expression, "frameId": frame, "context": "repl"}),
        );

        body["result"].as_str().unwrap_or("").to_string()
    }

    /// Ends the session and waits for `jacket` to leave.
    fn disconnect(mut self) {
        self.client
            .ok("disconnect", json!({"terminateDebuggee": true}));
        drop(self.client);
        assert!(self.jacket.wait().expect("jacket ends").success());
    }
}

#[test]
fn breakpoints_stepping_the_stack_output_and_the_exit_code() {
    let temp = project("jacket-debug-run", PROGRAM);
    let mut debugger = Debugger::start(&temp);

    debugger.launch(json!([{"line": 6}]));

    let (thread, reason) = debugger.stopped();

    assert_eq!(reason, "breakpoint");

    let (frame, procedure, line) = debugger.frame(&thread);

    assert_eq!((procedure.as_str(), line), ("add", 6));
    assert_eq!(debugger.evaluate(&frame, "1 + 2 * 3"), "7");
    // A backtick hands the line to lldb itself.
    assert!(
        debugger
            .evaluate(&frame, "`frame variable n")
            .contains("n = 1")
    );

    let scopes = debugger.client.ok("scopes", json!({"frameId": frame}));
    let locals = debugger.client.ok(
        "variables",
        json!({"variablesReference": scopes["scopes"][0]["variablesReference"]}),
    );
    let names: Vec<&str> = locals["variables"]
        .as_array()
        .expect("variables")
        .iter()
        .filter_map(|v| v["name"].as_str())
        .collect();

    assert!(
        names.contains(&"total") && names.contains(&"n"),
        "{names:?}"
    );

    debugger.client.ok("next", json!({"threadId": thread}));

    let (thread, reason) = debugger.stopped();

    assert_eq!(reason, "step");
    assert_eq!(debugger.frame(&thread).2, 7);

    // No breakpoints: the program runs to its end.
    debugger.client.ok(
        "setBreakpoints",
        json!({"source": {"path": debugger.source}, "breakpoints": []}),
    );
    debugger.client.ok("continue", json!({"threadId": thread}));

    let exited = debugger.client.event("exited");

    assert_eq!(exited["body"]["exitCode"], 3);
    debugger.client.event("terminated");

    let printed = debugger.client.output("stdout");

    assert!(printed.contains("adding 3"), "{printed}");
    assert!(printed.contains("total 6"), "{printed}");
    debugger.disconnect();
}

/// What `lldb-dap` does by itself with the breakpoints the editor forwards.
#[test]
fn a_condition_a_hit_count_and_a_log_point() {
    let temp = project("jacket-debug-conditions", PROGRAM);
    let mut debugger = Debugger::start(&temp);

    debugger.launch(json!([
        {"line": 6, "condition": "n == 2"},
        {"line": 7, "hitCondition": "3"},
        {"line": 4, "logMessage": "at n={n}"},
    ]));

    let (thread, _) = debugger.stopped();
    let (frame, _, line) = debugger.frame(&thread);

    assert_eq!(line, 6);
    assert!(
        debugger
            .evaluate(&frame, "`frame variable n")
            .contains("n = 2")
    );
    debugger.client.ok("continue", json!({"threadId": thread}));

    let (thread, _) = debugger.stopped();
    let (frame, _, line) = debugger.frame(&thread);

    assert_eq!(line, 7);
    assert!(
        debugger
            .evaluate(&frame, "`frame variable n")
            .contains("n = 3")
    );

    let logged = debugger.client.output("console");

    assert!(
        logged.contains("at n=1") && logged.contains("at n=3"),
        "{logged}"
    );
    debugger.disconnect();
}

#[test]
fn a_trap_stops_where_it_happened() {
    let temp = project("jacket-debug-trap", TRAP);
    let mut debugger = Debugger::start(&temp);

    debugger.launch(json!([]));

    let (thread, reason) = debugger.stopped();

    assert_eq!(reason, "exception");

    let stack = debugger
        .client
        .ok("stackTrace", json!({"threadId": thread}));
    let frames = stack["stackFrames"].as_array().expect("frames");

    assert!(
        frames
            .iter()
            .any(|f| f["name"] == "stop_here" && f["line"] == 4),
        "{stack}"
    );
    debugger.disconnect();
}

#[test]
fn a_build_that_fails_and_a_program_that_cannot_start_fail_the_launch() {
    let temp = project("jacket-debug-broken", "main :: () { nothing(); }\n");
    let mut debugger = Debugger::start(&temp);
    let refused = debugger.client.request("launch", json!({}));

    assert_eq!(refused["success"], false, "{refused}");

    let console = debugger.client.output("console");

    assert!(console.contains("nothing"), "{console}");

    // The session is still there: the next launch builds what is now on disk.
    temp.write("main.jai", PROGRAM);

    let launch = debugger
        .client
        .send("launch", json!({"cwd": "/no/such/folder"}));

    // `lldb-dap` may say how the start went at once, or once the configuration is done.
    let refused = match debugger.client.event_or_response("initialized", launch) {
        Ok(_) => {
            debugger.client.send("configurationDone", json!({}));
            debugger.client.response(launch)
        }
        Err(refused) => refused,
    };

    assert_eq!(refused["success"], false, "{refused}");
    assert!(
        refused["body"]["error"]["format"]
            .as_str()
            .is_some_and(|message| message.contains("chdir failed")),
        "{refused}"
    );
    debugger.disconnect();
}

#[test]
fn two_sessions_of_one_project_debug_at_once() {
    let temp = project("jacket-debug-two", PROGRAM);
    let mut first = Debugger::start(&temp);

    first.launch(json!([{"line": 6}]));
    first.stopped();

    let mut second = Debugger::start(&temp);

    second.launch(json!([{"line": 7}]));

    let (thread, _) = second.stopped();

    assert_eq!(second.frame(&thread).2, 7);
    second.disconnect();
    first.disconnect();
}

/// Whether a process still runs: one that has ended and is not yet reaped does not.
fn runs(pid: u32) -> bool {
    Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .is_ok_and(|out| {
            let state = String::from_utf8_lossy(&out.stdout);

            !state.trim().is_empty() && !state.trim().starts_with('Z')
        })
}

#[test]
fn an_editor_that_goes_without_a_disconnect_leaves_no_program_running() {
    let temp = project("jacket-debug-gone", "main :: () { while true {} }\n");
    let mut debugger = Debugger::start(&temp);

    debugger.launch(json!([]));

    let process = debugger.client.event("process");
    let pid = process["body"]["systemProcessId"]
        .as_u64()
        .and_then(|pid| u32::try_from(pid).ok())
        .expect("a process id");

    assert!(runs(pid));
    drop(debugger.client);
    debugger.jacket.wait().expect("jacket ends");

    let gave_up = Instant::now() + Duration::from_secs(10);

    while runs(pid) && Instant::now() < gave_up {
        std::thread::sleep(Duration::from_millis(20));
    }

    assert!(!runs(pid), "the program still runs");
}

/// Two types both called `Point`: each variable is shown with its own.
const NAMESAKES: &str = r#"#import "Basic";

Colour :: enum { RED; GREEN; }

near :: () {
    Point :: struct { x: int; y: int; }
    a := Point.{1, 2};
    numbers: [..] int;
    array_add(*numbers, 7, 8);

    {
        Point :: struct { name: string; colour: Colour; }
        b := Point.{"here", .GREEN};
        pointer := *a;

        print("% % % %\\n", a, b, pointer.x, numbers);
    }
}

main :: () {
    near();
}
"#;

#[test]
fn variables_are_jai_values_each_with_its_own_type() {
    let temp = project("jacket-debug-values", NAMESAKES);
    let mut debugger = Debugger::start(&temp);

    debugger.launch(json!([{"line": 16}]));

    let (thread, _) = debugger.stopped();
    let (frame, ..) = debugger.frame(&thread);

    assert_eq!(debugger.evaluate(&frame, "a"), "{x = 1, y = 2}");
    assert_eq!(
        debugger.evaluate(&frame, "b"),
        r#"{name = "here", colour = GREEN}"#
    );
    assert_eq!(debugger.evaluate(&frame, "a.x + a.y * 10"), "21");
    assert_eq!(debugger.evaluate(&frame, "pointer.x"), "1");
    assert_eq!(debugger.evaluate(&frame, "numbers[1]"), "8");
    assert_eq!(debugger.evaluate(&frame, "b.name"), r#""here""#);

    let refused = debugger.client.request(
        "evaluate",
        json!({"expression": "cast(*Point) *a", "frameId": frame}),
    );

    assert_eq!(refused["success"], false, "{refused}");
    debugger.disconnect();
}

/// An index past the end of an array, which a check of the language ends the program for.
const OUT_OF_BOUNDS: &str = r#"#import "Basic";

fail :: (n: int) {
    values: [3] int;
    print("%\\n", values[n]);
}

main :: () {
    fail(5);
}
"#;

#[test]
fn a_failed_check_stops_at_its_line_with_the_message() {
    let temp = project("jacket-debug-check", OUT_OF_BOUNDS);
    let mut debugger = Debugger::start(&temp);

    debugger.launch(json!([]));

    let stop = debugger.client.event("stopped");

    assert_eq!(stop["body"]["reason"], "exception", "{stop}");

    let text = stop["body"]["text"].as_str().unwrap_or_default();

    assert!(
        text.contains("main.jai:5") && text.contains("bounds"),
        "{stop}"
    );

    let thread = stop["body"]["threadId"].clone();
    let (frame, procedure, line) = debugger.frame(&thread);

    assert_eq!((procedure.as_str(), line), ("fail", 5));

    // What an editor shows at the stop.
    let info = debugger
        .client
        .ok("exceptionInfo", json!({"threadId": thread}));

    assert!(
        info["description"]
            .as_str()
            .is_some_and(|text| text.contains("bounds")),
        "{info}"
    );
    assert_eq!(debugger.evaluate(&frame, "n"), "5");
    debugger.client.ok("continue", json!({"threadId": thread}));

    let exited = debugger.client.event("exited");

    assert_eq!(exited["body"]["exitCode"], 1);
    debugger.disconnect();
}

#[test]
fn a_launch_after_a_build_that_failed_debugs_the_program() {
    let temp = project("jacket-debug-again", "main :: () { nothing(); }\n");
    let mut debugger = Debugger::start(&temp);
    let refused = debugger.client.request("launch", json!({}));

    assert_eq!(refused["success"], false, "{refused}");
    temp.write("main.jai", PROGRAM);
    debugger.launch(json!([{"line": 6}]));
    assert_eq!(debugger.stopped().1, "breakpoint");
    debugger.disconnect();
}

#[test]
fn an_argument_that_is_not_utf_8_is_refused() {
    use std::os::unix::ffi::OsStrExt;

    let temp = project("jacket-debug-argument", PROGRAM);
    let jacket = Path::new(env!("CARGO_BIN_EXE_jacket"));
    let _ = toolchain::paired_jaic(jacket);
    let out = Command::new(jacket)
        .args(["debug", "--"])
        .arg(std::ffi::OsStr::from_bytes(b"caf\xe9"))
        .current_dir(temp.path())
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .stdin(Stdio::null())
        .output()
        .expect("start jacket");

    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("UTF-8"),
        "{out:?}"
    );
}

/// A view that says it has far more elements than memory could hold.
const GARBAGE_VIEW: &str = r#"#import "Basic";

main :: () {
    bytes: [] u8;
    byte: u8;
    bytes.data = *byte;
    bytes.count = 1_000_000_000_000;
    print("%\n", bytes.count);
}
"#;

#[test]
fn a_view_with_a_huge_count_is_listed_in_part() {
    let temp = project("jacket-debug-huge", GARBAGE_VIEW);
    let mut debugger = Debugger::start(&temp);

    debugger.launch(json!([{"line": 8}]));

    let (thread, _) = debugger.stopped();
    let (frame, ..) = debugger.frame(&thread);
    let view = debugger
        .client
        .ok("evaluate", json!({"expression": "bytes", "frameId": frame}));
    let listed = debugger.client.ok(
        "variables",
        json!({"variablesReference": view["variablesReference"]}),
    );
    let listed = listed["variables"].as_array().expect("variables");

    assert!(listed.len() <= 10_001, "{}", listed.len());
    assert!(
        listed.last().is_some_and(|last| last["name"] == "..."),
        "{:?}",
        listed.last()
    );
    debugger.disconnect();
}

#[test]
fn a_variable_not_reached_yet_is_not_shown() {
    let temp = project("jacket-debug-unreached", PROGRAM);
    let mut debugger = Debugger::start(&temp);

    debugger.launch(json!([{"line": 6}]));

    let (thread, _) = debugger.stopped();
    let (frame, ..) = debugger.frame(&thread);
    let scopes = debugger.client.ok("scopes", json!({"frameId": frame}));
    let locals = debugger.client.ok(
        "variables",
        json!({"variablesReference": scopes["scopes"][0]["variablesReference"]}),
    );
    let names: Vec<&str> = locals["variables"]
        .as_array()
        .expect("variables")
        .iter()
        .filter_map(|v| v["name"].as_str())
        .collect();

    assert!(names.contains(&"n") && !names.contains(&"sum"), "{names:?}");
    debugger.disconnect();
}

/// Names that are a local in one place and a global in another, and a name declared twice.
const NAMES: &str = r#"#import "Basic";
#load "bag.jai";

total: float64 = 2.5;

count :: () {
    total := 7;
    x := 1;
    {
        x := 2;
        print("% %\n", x, total);
    }
    print("%\n", x);
}

main :: () {
    bag: Bag;
    for bag
        print("%\n", it);
    print("%\n", total);
    count();
}
"#;

impl Debugger {
    /// The variables of the scope called `scope` in `frame`, as name and value.
    fn variables(&mut self, frame: &Value, scope: &str) -> Vec<(String, String)> {
        let scopes = self.client.ok("scopes", json!({"frameId": frame}));
        let reference = scopes["scopes"]
            .as_array()
            .expect("scopes")
            .iter()
            .find(|s| s["name"] == scope)
            .unwrap_or_else(|| panic!("no `{scope}` in {scopes}"))["variablesReference"]
            .clone();
        let variables = self
            .client
            .ok("variables", json!({"variablesReference": reference}));
        let text = |v: &Value| v.as_str().unwrap_or("").to_string();

        variables["variables"]
            .as_array()
            .expect("variables")
            .iter()
            .map(|v| (text(&v["name"]), text(&v["value"])))
            .collect()
    }
}

/// Declares `it` far down a file of its own, below every line of the loop's procedure.
const BAG: &str = r"Bag :: struct { items: [2] int; }



















for_expansion :: (bag: Bag, body: Code, flags: For_Flags) #expand {
    for i: 0..1 {
        `it := bag.items[i] + 40;
        `it_index := i;
        #insert body;
    }
}
";

#[test]
fn a_name_is_read_in_the_scope_it_is_listed_in() {
    let temp = project("jacket-debug-names", NAMES);

    temp.write("bag.jai", BAG);

    let mut debugger = Debugger::start(&temp);

    debugger.launch(json!([{"line": 19}]));

    // A variable a `for_expansion` declares, in another file than the loop.
    let (thread, _) = debugger.stopped();
    let (frame, ..) = debugger.frame(&thread);
    let locals = debugger.variables(&frame, "Locals");

    assert!(
        locals
            .iter()
            .any(|(name, value)| name == "it" && value == "40"),
        "{locals:?}"
    );
    debugger.client.ok(
        "setBreakpoints",
        json!({"source": {"path": debugger.source}, "breakpoints": [{"line": 11}]}),
    );
    debugger.client.ok("continue", json!({"threadId": thread}));

    let (thread, _) = debugger.stopped();
    let (frame, ..) = debugger.frame(&thread);
    let globals = debugger.variables(&frame, "Globals");

    assert!(
        globals
            .iter()
            .any(|(name, value)| name.contains("total") && value == "2.5"),
        "{globals:?}"
    );
    // The innermost declaration of a name is the one in scope.
    assert_eq!(debugger.evaluate(&frame, "x"), "2");
    assert_eq!(debugger.evaluate(&frame, "total"), "7");
    debugger.disconnect();
}

/// A metaprogram that builds `main.jai` with the overflow check, which is off by default.
const CHECKED_BUILD: &str = r#"#import "Basic";
#import "Compiler";

#run {
    set_build_options_dc(.{do_output = false});
    w := compiler_create_workspace();
    options := get_build_options(w);
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "main";
    options.arithmetic_overflow_check = .FATAL;
    set_build_options(options, w);
    add_build_file("main.jai", w);
}
"#;

const OVERFLOW: &str = r#"#import "Basic";

add :: (n: u8) {
    sum := n + 10;
    print("%\n", sum);
}

main :: () {
    add(250);
}
"#;

#[test]
fn an_overflow_and_a_check_of_an_optimized_build_stop_at_their_lines() {
    let temp = project("jacket-debug-overflow", OVERFLOW);

    temp.write("jacket.toml", "[project]\nentry = \"build.jai\"\n");
    temp.write("build.jai", CHECKED_BUILD);

    let mut debugger = Debugger::start(&temp);

    debugger.launch(json!([]));

    let stop = debugger.client.event("stopped");

    assert_eq!(stop["body"]["reason"], "exception", "{stop}");
    assert!(
        stop["body"]["text"]
            .as_str()
            .is_some_and(|text| text.contains("arithmetic overflow")),
        "{stop}"
    );

    let (_, procedure, line) = debugger.frame(&stop["body"]["threadId"]);

    assert_eq!((procedure.as_str(), line), ("add", 4));
    debugger.disconnect();

    // The same check in an optimized build, where `lldb` marks each frame as optimized.
    let temp = project("jacket-debug-optimized", OVERFLOW);
    let optimized = CHECKED_BUILD.replace(
        "options.arithmetic_overflow_check = .FATAL;",
        "options.arithmetic_overflow_check = .FATAL;\n    set_optimization(*options, .OPTIMIZED);\n    options.emit_debug_info = .DEFAULT;",
    );

    temp.write("jacket.toml", "[project]\nentry = \"build.jai\"\n");
    temp.write("build.jai", &optimized);

    let mut debugger = Debugger::start(&temp);

    debugger.launch(json!([]));

    let stop = debugger.client.event_of(&["stopped", "exited"]);

    assert_eq!(stop["body"]["reason"], "exception", "{stop}");

    let (_, procedure, _) = debugger.frame(&stop["body"]["threadId"]);

    assert!(
        procedure == "add" || procedure == "add [opt]",
        "{procedure}"
    );
    debugger.disconnect();
}
