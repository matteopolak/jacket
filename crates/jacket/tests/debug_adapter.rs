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
        Self::start_in(temp.path(), options)
    }

    /// `jacket debug` in `folder`, initialized.
    fn start_in(folder: &Path, options: &[&str]) -> Self {
        Self::start_among(folder, options, &[])
    }

    /// As [`Debugger::start_in`], with variables set for `jacket`.
    fn start_among(folder: &Path, options: &[&str], env: &[(&str, &Path)]) -> Self {
        if let Err(missing) = jaic_debug::native::lldb_dap::find() {
            panic!("{missing}");
        }

        let jacket = Path::new(env!("CARGO_BIN_EXE_jacket"));
        let _ = toolchain::paired_jaic(jacket);
        let mut jacket = Command::new(jacket)
            .arg("debug")
            .args(options)
            .current_dir(folder)
            .env("JAIC_STDLIB", test_support::repo::stdlib())
            .envs(env.iter().copied())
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
        assert_eq!(capabilities["supportsSetVariable"], true);
        // Restarting is a new launch, which builds again.
        assert_ne!(capabilities["supportsRestartRequest"], true);
        assert_eq!(capabilities["exceptionBreakpointFilters"], json!([]));

        Self {
            client,
            jacket,
            source: folder.join("main.jai").display().to_string(),
        }
    }

    /// Launches the program with `breakpoints` set in `main.jai`, and lets it run.
    fn launch(&mut self, breakpoints: Value) {
        let made = self.set_breakpoints(breakpoints);

        for breakpoint in made.as_array().expect("breakpoints") {
            assert_eq!(breakpoint["verified"], true, "{made}");
        }
    }

    /// Launches with `breakpoints` in the program, and returns what was made of each.
    fn set_breakpoints(&mut self, breakpoints: Value) -> Value {
        let launch = self.client.send("launch", json!({}));

        self.client.event_of_request("initialized", launch);

        let set = self.client.ok(
            "setBreakpoints",
            json!({"source": {"path": self.source}, "breakpoints": breakpoints}),
        );

        self.client.ok("configurationDone", json!({}));

        set["breakpoints"].clone()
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

#[test]
fn a_hit_count_that_cannot_be_read_is_refused_and_never_stops() {
    let temp = project("jacket-debug-bad-hit-count", PROGRAM);
    let mut debugger = Debugger::start(&temp);
    let made = debugger.set_breakpoints(json!([
        {"line": 6, "hitCondition": "often"},
        {"line": 7, "hitCondition": "% 0"},
    ]));

    assert_eq!(made[0]["verified"], false, "{made}");
    assert_eq!(made[0]["line"], 6, "{made}");
    assert_eq!(made[1]["verified"], false, "{made}");
    assert_eq!(
        made[1]["message"],
        "`% 0` is not a hit count: write `3`, `== 3`, `>= 3`, `> 3` or `% 3`, with a number above 0 after `%`"
    );

    let events = debugger.client.events_until("terminated");

    assert!(
        events.iter().all(|event| event["event"] != "stopped"),
        "{events:?}"
    );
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

    let refused = debugger
        .client
        .request("launch", json!({"cwd": "/no/such/folder"}));

    assert_eq!(refused["success"], false, "{refused}");
    assert!(
        refused["body"]["error"]["format"]
            .as_str()
            .is_some_and(|message| message.contains("working directory `/no/such/folder`")),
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
        json!({"expression": "cast(*Point) a", "frameId": frame}),
    );

    assert_eq!(refused["success"], false, "{refused}");
    assert_eq!(debugger.evaluate(&frame, "pointer.*"), "{x = 1, y = 2}");

    let star = debugger.client.request(
        "evaluate",
        json!({"expression": "*pointer", "frameId": frame}),
    );

    assert_eq!(star["success"], false, "{star}");
    assert!(star.to_string().contains("write `p.*`"), "{star}");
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
        text.ends_with(
            "main.jai:5: error: array bounds check failed: index 5 is outside an array of 3 elements"
        ),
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

    assert!(
        stop["body"]["text"]
            .as_str()
            .is_some_and(|text| text.ends_with("arithmetic overflow computing 250 + 10 as u8")),
        "{stop}"
    );

    let (_, procedure, _) = debugger.frame(&stop["body"]["threadId"]);

    assert!(
        procedure == "add" || procedure == "add [opt]",
        "{procedure}"
    );
    debugger.disconnect();
}

/// A metaprogram that links the program itself.
const CUSTOM_LINK: &str = r#"#import "Basic";
#import "Compiler";
#import "Process";

#run {
    set_build_options_dc(.{do_output = false});
    w := compiler_create_workspace();
    options := get_build_options(w);
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "main";
    options.use_custom_link_command = true;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_file("main.jai", w);

    while true {
        message := compiler_wait_for_message();

        if message.kind == .PHASE {
            phase := cast(*Message_Phase) message;

            if phase.phase == .READY_FOR_CUSTOM_LINK_COMMAND {
                command: [..] string;
                array_add(*command, "cc", "-o", "main");
                for phase.compiler_generated_object_files array_add(*command, it);
                for phase.user_libraries array_add(*command, it);
                result := run_command(..command);
                if result.exit_code == 0 compiler_custom_link_command_is_complete(w);
            }
        }

        if message.kind == .COMPLETE break;
    }

    compiler_end_intercept(w);
}
"#;

/// A metaprogram that appends data to the executable it had built, as one that packs assets does.
const APPENDS: &str = r#"#import "Basic";
#import "Compiler";
#import "File";

#run {
    set_build_options_dc(.{do_output = false});
    w := compiler_create_workspace();
    options := get_build_options(w);
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "main";
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_file("main.jai", w);

    while true {
        message := compiler_wait_for_message();

        if message.kind == .COMPLETE break;
    }

    compiler_end_intercept(w);
    program, read := read_entire_file("main");
    assert(read);
    assert(write_entire_file("main", tprint("%appended", program)));
}
"#;

/// The types of a program are those of its build, however its executable came to be.
#[test]
fn a_program_linked_or_edited_by_its_metaprogram_is_shown_with_its_types() {
    for (name, build) in [
        ("jacket-debug-linked", CUSTOM_LINK),
        ("jacket-debug-edited", APPENDS),
    ] {
        let temp = project(name, PROGRAM);

        temp.write("jacket.toml", "[project]\nentry = \"build.jai\"\n");
        temp.write("build.jai", build);

        let mut debugger = Debugger::start(&temp);

        debugger.launch(json!([{"line": 6}]));

        let (thread, _) = debugger.stopped();
        let (frame, ..) = debugger.frame(&thread);

        assert_eq!(debugger.evaluate(&frame, "total * 10 + n"), "1", "{name}");
        debugger.disconnect();
    }
}

/// The protocol is JSON, which has no way to name such a folder: the editor has to name one.
/// Linux only: the file systems of macOS take no name that is not UTF-8.
#[cfg(target_os = "linux")]
#[test]
fn a_working_folder_that_is_not_utf_8_is_refused() {
    use std::os::unix::ffi::OsStrExt;

    let temp = TempDir::new("jacket-debug-folder");
    let folder = temp.path().join(std::ffi::OsStr::from_bytes(b"caf\xe9"));
    let source = temp.path().join("main.jai").display().to_string();

    temp.write("main.jai", PROGRAM);
    std::fs::create_dir(&folder).unwrap();

    let mut debugger = Debugger::start_in(&folder, &[&source]);
    let refused = debugger.client.request("launch", json!({}));

    assert_eq!(refused["success"], false, "{refused}");
    assert!(
        refused["message"]
            .as_str()
            .is_some_and(|message| message.contains("is not UTF-8")),
        "{refused}"
    );

    // A folder the editor names is the one the program runs in.
    let launch = debugger.client.send("launch", json!({"cwd": temp.path()}));

    debugger.client.event_of_request("initialized", launch);
    debugger.disconnect();
}

/// `visit` is called once for each name; lines 5 and 6 are inside it, 12 calls it in the loop.
const VISITS: &str = r#"#import "Basic";

visit :: (names: [] string, i: int) {
    name := names[i];
    first := i == 0;
    print("% %\n", name, first);
}

main :: () {
    names := string.["ann", "bo", "cleo", "dee"];
    for 0..3 {
        visit(names, it);
        print("next\n");
    }
}
"#;

/// A condition, a hit count and a log point are in the language's own expressions.
#[test]
fn conditions_and_log_points_are_jai_expressions() {
    let temp = project("jacket-debug-jai-conditions", VISITS);
    let mut debugger = Debugger::start(&temp);

    debugger.launch(json!([
        {"line": 5, "logMessage": "visit {i}: {name} of {names.count}, {nothing}"},
        {"line": 6, "condition": "name == \"cleo\" || names[i].count == 2"},
        {"line": 13, "hitCondition": ">= 3", "condition": "it != 0"},
    ]));

    let at = |debugger: &mut Debugger| {
        let (thread, reason) = debugger.stopped();
        let (frame, _, line) = debugger.frame(&thread);

        assert_eq!(reason, "breakpoint");

        let name = match line {
            6 => debugger.evaluate(&frame, "name"),
            _ => debugger.evaluate(&frame, "it"),
        };

        debugger.client.ok("continue", json!({"threadId": thread}));
        (line, name)
    };

    assert_eq!(at(&mut debugger), (6, "\"bo\"".into()));
    assert_eq!(at(&mut debugger), (6, "\"cleo\"".into()));
    // The third time the condition holds, which is when `it` is 3.
    assert_eq!(at(&mut debugger), (13, "3".into()));
    debugger.client.event("exited");

    let logged = debugger.client.output("console");

    assert!(
        logged.contains("visit 0: \"ann\" of 4, {`nothing` is not a variable of this frame}\n")
            && logged.contains("visit 3: \"dee\" of 4"),
        "{logged}"
    );
    debugger.disconnect();
}

/// A breakpoint that does not stop leaves a step going.
#[test]
fn a_step_goes_on_past_a_condition_that_does_not_hold() {
    let temp = project("jacket-debug-step-condition", VISITS);
    let mut debugger = Debugger::start(&temp);

    debugger.launch(json!([
        {"line": 12},
        // Inside the call stepped over, and on the line the step ends on.
        {"line": 6, "condition": "false"},
        {"line": 13, "condition": "it == 2"},
    ]));

    let (thread, _) = debugger.stopped();

    assert_eq!(debugger.frame(&thread).2, 12);
    debugger.client.ok("next", json!({"threadId": thread}));

    let (thread, reason) = debugger.stopped();

    assert_eq!((reason.as_str(), debugger.frame(&thread).2), ("step", 13));
    debugger.disconnect();
}

/// `using` members, a tagged union, a table, and an `Any` holding the union. Line 27 prints.
const CONTAINERS: &str = r#"#import "Basic";
#import "Hash_Table";

Entity :: struct { id: int; name: string; }
Door :: struct { using entity: Entity; open: bool; }
Handle :: struct { using target: *Door; }
Shape_Kind :: enum { CIRCLE; BOX; }
Vec :: struct { x: float; y: float; }
Shape :: union kind: Shape_Kind { .CIRCLE ,, radius: float; .BOX ,, box: Vec; }

main :: () {
    door: Door;
    door.id = 7;
    door.name = "front";
    handle := Handle.{*door};
    shape: Shape;
    shape.kind = .BOX;
    shape.box = .{1, 2};
    ages: Table(string, int);
    table_add(*ages, "ada", 36);
    table_add(*ages, "bo", 5);
    any: Any = shape;
    print("% % % % % %\n", door.id, handle.id, shape, ages.count, any, context.thread_index);
}
"#;

impl Debugger {
    /// The members listed under the value of `expression`, as name and value.
    fn members(&mut self, frame: &Value, expression: &str) -> Vec<(String, String)> {
        let value = self.client.ok(
            "evaluate",
            json!({"expression": expression, "frameId": frame}),
        );
        let listed = self.client.ok(
            "variables",
            json!({"variablesReference": value["variablesReference"]}),
        );
        let text = |v: &Value| v.as_str().unwrap_or("").to_string();

        listed["variables"]
            .as_array()
            .expect("variables")
            .iter()
            .map(|v| (text(&v["name"]), text(&v["value"])))
            .collect()
    }
}

#[test]
fn using_tagged_unions_tables_and_the_context_are_shown_as_the_program_has_them() {
    let temp = project("jacket-debug-containers", CONTAINERS);
    let mut debugger = Debugger::start(&temp);

    debugger.launch(json!([{"line": 23}]));

    let (thread, _) = debugger.stopped();
    let (frame, ..) = debugger.frame(&thread);

    // Through `using`, also one of a pointer.
    assert_eq!(debugger.evaluate(&frame, "door.id"), "7");
    assert_eq!(debugger.evaluate(&frame, "handle.name"), r#""front""#);
    assert_eq!(debugger.evaluate(&frame, "handle.entity.id"), "7");

    // Only the member the tag selects.
    let active = "{kind = BOX, box = {x = 1.0, y = 2.0}}";

    assert_eq!(debugger.evaluate(&frame, "shape"), active);
    assert_eq!(
        debugger.evaluate(&frame, "any"),
        format!("(Shape) {active}")
    );

    let names: Vec<String> = debugger
        .members(&frame, "shape")
        .into_iter()
        .map(|(name, _)| name)
        .collect();

    assert_eq!(names, ["kind", "box"]);

    // A table is its entries.
    let mut ages = debugger.members(&frame, "ages");

    ages.sort();
    assert_eq!(
        ages,
        [
            (r#"["ada"]"#.to_string(), "36".to_string()),
            (r#"["bo"]"#.to_string(), "5".to_string()),
        ]
    );

    let shown = debugger.evaluate(&frame, "ages");

    assert!(
        shown.starts_with('{') && shown.contains(r#""ada" = 36"#) && !shown.contains("hash"),
        "{shown}"
    );
    assert_eq!(debugger.evaluate(&frame, "ages.count"), "2");

    // A pointer a cast made opens into what it points to.
    let cast = debugger.members(&frame, "cast(*Door) handle.target");

    assert!(
        cast.contains(&("open".to_string(), "false".to_string())),
        "{cast:?}"
    );

    // The context's members are those the program names.
    let context = debugger.members(&frame, "context");

    assert!(
        context
            .iter()
            .any(|(name, value)| name == "thread_index" && value == "0")
            && context.iter().any(|(name, _)| name == "allocator")
            && !context.iter().any(|(name, _)| name == "base"),
        "{context:?}"
    );
    assert_eq!(debugger.evaluate(&frame, "context.thread_index"), "0");
    debugger.disconnect();
}

const ASSIGNED: &str = r#"#import "Basic";

Color :: enum { RED; GREEN; }
Perms :: enum_flags { READ; WRITE; EXEC; }
Point :: struct { x: s32; y: s32; }

total := 10;

main :: () {
    n := 1;
    small: u8 = 2;
    ratio: float = 0.5;
    wide := 1.5;
    on := false;
    color := Color.RED;
    perms := Perms.READ;
    point := Point.{1, 2};
    other := Point.{8, 9};
    numbers := int.[10, 20, 30];
    name := "before";
    longer := "afterwards";
    pointer := *point;
    print("% % % % % % % % % % % %\n", n, small, ratio, wide, on, color, perms, point, numbers, name, pointer == *other, total);
}
"#;

impl Debugger {
    /// The reference of the scope or member list that holds `path`'s last name.
    fn holding(&mut self, frame: &Value, scope: &str, path: &[&str]) -> Value {
        let scopes = self.client.ok("scopes", json!({"frameId": frame}));
        let mut reference = scopes["scopes"]
            .as_array()
            .expect("scopes")
            .iter()
            .find(|s| s["name"] == scope)
            .unwrap_or_else(|| panic!("no `{scope}` in {scopes}"))["variablesReference"]
            .clone();

        for name in path {
            let listed = self
                .client
                .ok("variables", json!({"variablesReference": reference}));

            reference = listed["variables"]
                .as_array()
                .expect("variables")
                .iter()
                .find(|v| v["name"] == *name)
                .unwrap_or_else(|| panic!("no `{name}` in {listed}"))["variablesReference"]
                .clone();
        }

        reference
    }

    /// `setVariable` of `name` in the list `reference` names: what it then shows, or why not.
    fn set(&mut self, reference: &Value, name: &str, value: &str) -> Result<String, String> {
        let seq = self.client.send(
            "setVariable",
            json!({"variablesReference": reference, "name": name, "value": value}),
        );
        let response = self.client.response(seq);
        let text = |v: &Value| v.as_str().unwrap_or("").to_string();

        if response["success"] == true {
            Ok(text(&response["body"]["value"]))
        } else {
            Err(text(&response["message"]))
        }
    }
}

#[test]
fn a_variable_is_set_to_what_the_program_then_reads() {
    let temp = project("jacket-debug-set", ASSIGNED);
    let mut debugger = Debugger::start(&temp);

    debugger.launch(json!([{"line": 23}]));

    let (thread, _) = debugger.stopped();
    let (frame, ..) = debugger.frame(&thread);
    let locals = debugger.holding(&frame, "Locals", &[]);

    for (name, value, shown) in [
        ("n", "total * 4", "40"),
        ("small", "200", "200"),
        ("ratio", "2", "2.0"),
        ("wide", "0.25", "0.25"),
        ("on", "n == 40", "true"),
        ("color", "GREEN", "GREEN"),
        ("perms", "WRITE | EXEC", "WRITE | EXEC"),
        ("point", "other", "{x = 8, y = 9}"),
        ("name", "longer", r#""afterwards""#),
        ("pointer", "cast(*Point) null", "null"),
    ] {
        assert_eq!(
            debugger.set(&locals, name, value),
            Ok(shown.to_string()),
            "{name} = {value}"
        );
    }

    let point = debugger.holding(&frame, "Locals", &["point"]);

    assert_eq!(debugger.set(&point, "x", "-3"), Ok("-3".to_string()));

    let numbers = debugger.holding(&frame, "Locals", &["numbers"]);

    assert_eq!(debugger.set(&numbers, "[1]", "21"), Ok("21".to_string()));

    let globals = debugger.holding(&frame, "Globals", &[]);

    assert_eq!(debugger.set(&globals, "total", "11"), Ok("11".to_string()));

    // What cannot be written says why, and changes nothing.
    for (name, value, why) in [
        ("small", "256", "does not fit"),
        ("n", "\"text\"", "s64"),
        ("name", "\"new\"", "string"),
        ("point", "7", "Point"),
        ("color", "BLUE", "BLUE"),
    ] {
        let refused = debugger.set(&locals, name, value).expect_err(value);

        assert!(refused.contains(why), "{name} = {value}: {refused}");
    }

    assert_eq!(debugger.evaluate(&frame, "small"), "200");

    debugger.client.ok("continue", json!({"threadId": thread}));
    debugger.client.event("terminated");

    let output = debugger.client.output("stdout");

    assert!(
        output.contains(
            "40 200 2 0.25 true GREEN WRITE | EXEC {-3, 9} [10, 21, 30] afterwards false 11"
        ),
        "{output}"
    );
    debugger.disconnect();
}

const TESTS: &str = r#"#import "Extensions/Testing";

first :: (t: *Test) { print("ran the first\n"); } @Test

second :: (t: *Test) {
    total := 40;
    total += 2;
    write_entire_file("beside.txt", "here");
    print("ran the second: %\n", total);
    expect(total == 42);
} @Test

#import "Basic";
#import "File";
"#;

fn tested_project(name: &str) -> TempDir {
    let temp = TempDir::new(name);

    temp.write("jacket.toml", "[project]\n");
    temp.write("tests/numbers.jai", TESTS);
    temp
}

#[test]
fn one_test_is_built_as_jacket_test_builds_it_and_debugged_in_its_folder() {
    let temp = tested_project("jacket-debug-test");
    let mut debugger = Debugger::start_with(&temp, &["--test", "--exact", "second"]);

    debugger.source = temp.path().join("tests/numbers.jai").display().to_string();
    debugger.launch(json!([{"line": 8}]));

    let (thread, _) = debugger.stopped();
    let (frame, procedure, line) = debugger.frame(&thread);

    assert_eq!((procedure.as_str(), line), ("second", 8));
    assert_eq!(debugger.evaluate(&frame, "total"), "42");
    debugger.client.ok("continue", json!({"threadId": thread}));

    let events = debugger.client.events_until("terminated");
    let exited = events
        .iter()
        .find(|event| event["event"] == "exited")
        .expect("it exited");

    assert_eq!(exited["body"]["exitCode"], 0, "{events:?}");
    debugger.client.events.extend(events);

    let output = debugger.client.output("stdout");

    assert!(
        output.contains("ran the second: 42") && !output.contains("ran the first"),
        "{output}"
    );
    assert!(output.contains("1 passed"), "{output}");
    // It ran where `jacket test` runs it.
    assert!(temp.path().join("beside.txt").is_file());
    debugger.disconnect();
}

/// The test is built and run from a folder of the shared temporary one, which no one else may
/// read or put files into.
#[test]
#[cfg(unix)]
fn the_folder_a_test_is_debugged_from_is_private_and_removed() {
    use std::os::unix::fs::PermissionsExt;

    let temp = tested_project("jacket-debug-test-folder");
    let shared = TempDir::new("jacket-debug-shared");
    let mut debugger = Debugger::start_among(
        temp.path(),
        &["--test", "--exact", "second"],
        &[("TMPDIR", shared.path())],
    );

    debugger.source = temp.path().join("tests/numbers.jai").display().to_string();
    debugger.launch(json!([{"line": 8}]));
    debugger.stopped();

    let made: Vec<_> = std::fs::read_dir(shared.path())
        .unwrap()
        .map(|entry| entry.unwrap())
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("jacket-debug-")
        })
        .collect();

    assert_eq!(made.len(), 1, "{made:?}");
    assert_eq!(
        made[0].metadata().unwrap().permissions().mode() & 0o777,
        0o700
    );

    let folder = made[0].path();

    debugger.disconnect();
    assert!(!folder.exists(), "{}", folder.display());
}

/// `-exe` leaves jacket no output folder, so the report of the build goes to a temporary one.
#[test]
fn a_program_placed_by_exe_is_debugged_and_leaves_no_temporary_folder() {
    let temp = project("jacket-debug-exe", PROGRAM);
    let shared = TempDir::new("jacket-debug-exe-shared");
    let mut debugger = Debugger::start_among(
        temp.path(),
        &["main.jai", "-exe", "prog"],
        &[("TMPDIR", shared.path())],
    );

    debugger.launch(json!([{"line": 6}]));
    debugger.stopped();

    let left: Vec<_> = std::fs::read_dir(shared.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .filter(|name| name.to_string_lossy().starts_with("jacket-debug-"))
        .collect();

    assert!(left.is_empty(), "{left:?}");
    debugger.disconnect();
}

#[test]
fn a_selection_of_other_than_one_test_is_refused() {
    let temp = tested_project("jacket-debug-tests");
    let mut debugger = Debugger::start_with(&temp, &["--test"]);
    let refused = debugger.client.request("launch", json!({}));

    assert_eq!(refused["success"], false, "{refused}");

    let console = debugger.client.output("console");

    assert!(
        console.contains("one test") && console.contains("first") && console.contains("second"),
        "{console}"
    );
    debugger.disconnect();
}

/// A `using` parameter, a `using` of a pointer and a `using` local. Line 13 adds.
const LENT: &str = r#"#import "Basic";

Point :: struct { x: int; y: int; }
Door :: struct { id: int; }

sum :: (using door: Door, at: *Point) -> int {
    using at;
    using offset := Point.{30, 40};
    extra := 1;
    {
        id := 99;
        extra += id;
    }
    return extra + offset.x;
}

main :: () {
    place := Point.{3, 4};
    print("%\n", sum(.{7}, *place));
}
"#;

#[test]
fn the_members_a_using_takes_answer_to_their_own_names() {
    let temp = project("jacket-debug-lent", LENT);
    let mut debugger = Debugger::start(&temp);

    debugger.launch(json!([{"line": 14, "condition": "id == 7 && at.x == 3"}]));

    let (thread, _) = debugger.stopped();
    let (frame, ..) = debugger.frame(&thread);

    // The parameter's, the local's and the pointer's; a variable of the same name comes first.
    assert_eq!(debugger.evaluate(&frame, "id"), "7");
    assert_eq!(debugger.evaluate(&frame, "offset.y"), "40");
    assert_eq!(debugger.evaluate(&frame, "x + at.y"), "7");
    debugger.disconnect();
}
