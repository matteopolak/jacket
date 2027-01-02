//! What bounds compile-time code in the editor: a budget of steps for each evaluation, and a
//! wall-clock limit for the whole check. Both are the client's settings
//! (`compileTime.evaluationBudget`, `compileTime.checkTimeLimit`); a project cannot set them.
use jai_language_server::{JsonSession, Limits};
use serde_json::{Value, json};
use test_support::lsp::server::{Diagnostic, Doc, Expect::Is, Server, Setup};

const SOURCE: &str = r"spin :: () { while true {} }
#run spin();

Info :: ($T: Type) -> *Type_Info {
    TI :: type_info(T);
    return TI;
}

Point :: struct { x: int; }

main :: () {
    info := Info(Point);
    sum := #run 1 + 2;
}
";

fn errors(diagnostics: Vec<Diagnostic>) -> Vec<Diagnostic> {
    diagnostics
        .into_iter()
        .filter(|d| d.severity == 1)
        .collect()
}

/// A setup with these `compileTime` settings.
fn with_compile_time(compile_time: Value) -> Setup {
    Setup::stdlib().settings(json!({ "compileTime": compile_time }))
}

#[test]
fn only_the_runaway_run_is_reported_where_it_was_started() {
    // The budget must run out first; on a slow machine 200M steps outlast the default time limit.
    let (mut server, main) = with_compile_time(json!({ "checkTimeLimit": 0.0 })).open(SOURCE);
    let errors = errors(server.diagnostics(&main));
    let lines: Vec<u32> = errors.iter().map(|d| d.range.start.line).collect();

    assert_eq!(lines, [1], "{errors:#?}");
    let message = &errors[0].message;

    assert!(
        message.contains("execution budget exhausted (100000000 steps)"),
        "{message}"
    );
    assert!(message.contains("still running `spin` at"), "{message}");
    assert!(message.contains("main.jai:1"), "{message}");
}

/// Runs of 100 thousand steps pass under the default budget but not under a smaller one.
const HEAVY: &str = r"count :: (n: int) -> int {
    total := 0;
    for 0..n { total += it; }
    return total;
}
light :: #run count(10);
heavy :: #run count(100000);
main :: () { total := light + heavy; total += 1; }
";

fn heavy_server() -> (Server, Doc) {
    Setup::stdlib()
        .project(&[("main.jai", HEAVY)])
        .open_disk("main.jai")
}

#[test]
fn the_evaluation_budget_bounds_each_evaluation() {
    let (mut server, main) = heavy_server();

    assert_eq!(errors(server.diagnostics(&main)), []);
    server.configure(json!({ "compileTime": { "evaluationBudget": 20_000 } }));
    let found = errors(server.diagnostics(&main));
    let lines: Vec<u32> = found.iter().map(|d| d.range.start.line).collect();

    assert_eq!(lines, [6], "{found:#?}");
    assert!(
        found[0].message.contains("(20000 steps)"),
        "{}",
        found[0].message
    );
    assert!(
        found[0]
            .message
            .contains("raise the compile-time evaluation budget"),
        "{}",
        found[0].message
    );
    // Zero is no limit.
    server.configure(json!({ "compileTime": { "evaluationBudget": 0 } }));
    assert_eq!(errors(server.diagnostics(&main)), []);
}

#[test]
fn a_project_cannot_raise_the_budget() {
    // `[check]` is not a setting of the project: it is a problem in the file, and the budget
    // stays what the client set.
    let (mut server, main) = Setup::stdlib()
        .project(&[
            ("main.jai", HEAVY),
            ("jacket.toml", "[check]\nmax_blocks = 0\nmax_seconds = 0\n"),
        ])
        .open_disk("main.jai");

    server.configure(json!({ "compileTime": { "evaluationBudget": 20_000 } }));
    let config = server.open_disk("jacket.toml");
    let problems = server.diagnostics(&config);

    assert_eq!(problems.len(), 1, "{problems:#?}");
    assert!(
        problems[0].message.contains("unknown setting `check`"),
        "{problems:#?}"
    );
    // The first publications of an opened file can be empty; wait for the check to finish.
    server.settle();

    let found = errors(server.diagnostics(&main));

    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(
        found[0]
            .message
            .contains("execution budget exhausted (20000 steps)"),
        "{found:#?}"
    );
}

#[test]
fn the_wall_clock_limit_stops_the_check_with_one_notice() {
    let (mut server, main) =
        with_compile_time(json!({ "evaluationBudget": 0, "checkTimeLimit": 0.3 }))
            .project(&[("main.jai", SOURCE)])
            .open_disk("main.jai");
    let found = server.diagnostics(&main);
    let notices: Vec<_> = found
        .iter()
        .filter(|d| d.message.contains("checking stopped"))
        .collect();

    assert_eq!(notices.len(), 1, "{found:#?}");
    assert_eq!(notices[0].severity, 2);
    assert!(
        notices[0]
            .message
            .starts_with("checking stopped after 0.3 s; results are partial"),
        "{}",
        notices[0].message
    );
    assert_eq!(errors(found), []);
}

/// A module's alias is finished when hovered, not when the check ran: the limit that bounded the
/// check must not fail that.
#[test]
fn a_hover_after_the_time_limit_passed_still_describes_a_module_alias() {
    use std::time::{Duration, Instant};
    let text = "#import \"Basic\";\nB :: #import \"Basic\";\nmain :: () { B.print(\"x\"); }\n";
    let started = Instant::now();
    let (mut unlimited, doc) = with_compile_time(json!({ "checkTimeLimit": 0.0 })).open(text);

    let _ = unlimited.diagnostics(&doc);
    // A limit the check meets however slow the machine is.
    let limit = (started.elapsed().as_secs_f64() * 5.0).max(1.0);
    let (mut server, main) = with_compile_time(json!({ "checkTimeLimit": limit })).open(text);
    let found = server.diagnostics(&main);

    assert!(
        found
            .iter()
            .all(|d| !d.message.contains("checking stopped")),
        "{found:#?}"
    );
    std::thread::sleep(Duration::from_secs_f64(limit + 0.2));
    server
        .hover(&main, "B ::")
        .check(&[Is("B :: #import \"Basic\"")]);
}

/// The evaluations `jai.showCompileTimeCosts` lists for the program `doc` is in: each one's
/// line and steps.
fn compile_time_costs(server: &mut Server, doc: &Doc) -> Vec<(u64, u64)> {
    let position = json!({ "line": 0, "character": 0 });
    let rows = server.execute(
        "jai.showCompileTimeCosts",
        &json!([{ "uri": doc.uri(), "position": position }]),
    );

    rows.as_array()
        .unwrap_or_else(|| panic!("not a list: {rows}"))
        .iter()
        .map(|row| {
            (
                row["range"]["start"]["line"].as_u64().unwrap(),
                row["steps"].as_u64().unwrap(),
            )
        })
        .collect()
}

#[test]
fn costly_evaluations_get_a_lens_and_a_ranked_list() {
    let (mut server, main) = with_compile_time(json!({ "costLensSteps": 5000 }))
        .project(&[("main.jai", HEAVY)])
        .open_disk("main.jai");
    let lenses: Vec<_> = server
        .code_lenses(&main)
        .into_iter()
        .filter(|l| l.command == "jai.showCompileTimeCosts")
        .collect();

    // Only `heavy` is above the threshold; `light` stays clean.
    assert_eq!(lenses.len(), 1, "{lenses:#?}");
    assert_eq!(lenses[0].range.start.line, 6);
    let title = &lenses[0].title;

    assert!(title.contains(" steps · "), "{title}");
    let costs = compile_time_costs(&mut server, &main);

    assert!(costs.len() >= 2, "{} evaluations", costs.len());
    assert_eq!(costs[0].0, 6);
    assert!(costs.windows(2).all(|w| w[0].1 >= w[1].1), "{costs:?}");
    assert!(costs[0].1 >= 100_000, "{}", costs[0].1);
}

#[test]
fn an_isolated_host_run_is_in_the_cost_list_at_its_own_directive() {
    let source = "#import \"Basic\";\n\n\n\n\nvalue :: #run,host (() -> int { total := 0; for 1..20000 total += it; return total; })();\nmain :: () { print(\"%\", value); }\n";
    // A program for another OS: `#run,host` runs in a compiler of its own.
    let other = if cfg!(windows) {
        jaic::target::TargetOs::Linux
    } else {
        jaic::target::TargetOs::Windows
    };
    let environment = test_support::lsp::environment_at(test_support::lsp::stdlib(), Some(other));
    let (mut server, main) = Setup::environment(environment)
        .settings(json!({ "compileTime": { "costLensSteps": 5000 } }))
        .project(&[("main.jai", source)])
        .open_disk("main.jai");
    let costs = compile_time_costs(&mut server, &main);

    assert!(
        costs
            .iter()
            .any(|&(line, steps)| line == 5 && steps >= 20_000),
        "{:#?}",
        costs.iter().take(5).collect::<Vec<_>>()
    );
    let lenses = server.code_lenses(&main);

    assert!(
        lenses
            .iter()
            .any(|l| l.command == "jai.showCompileTimeCosts" && l.range.start.line == 5),
        "{lenses:#?}"
    );
}

#[test]
fn cheap_evaluations_show_no_lens_by_default() {
    let (mut server, main) = heavy_server();
    let lenses = server.code_lenses(&main);

    assert!(
        lenses
            .iter()
            .all(|l| l.command != "jai.showCompileTimeCosts"),
        "{lenses:#?}"
    );
}

// These two stay on `JsonSession`: they are about which message the server sends a notice with,
// unasked. A server that defers publications, as `Server` does, says it only with the next
// message it handles.
fn send(session: &mut JsonSession, id: Option<u64>, method: &str, params: Value) -> Vec<Value> {
    let mut message = json!({ "jsonrpc": "2.0", "method": method, "params": params });

    if let Some(id) = id {
        message["id"] = json!(id);
    }

    session
        .handle_json(&message.to_string())
        .unwrap()
        .iter()
        .map(|m| serde_json::from_str(m).unwrap())
        .collect()
}

fn limit_notices(messages: &[Value]) -> Vec<&Value> {
    messages
        .iter()
        .filter(|m| m["method"] == "jai/compileTimeLimit")
        .collect()
}

const RUNAWAY: &str = "spin :: () { while true {} }\n#run spin();\nmain :: () {}\n";

fn open_runaway(s: &mut JsonSession, uri: &str) -> Vec<Value> {
    let mut messages = send(
        s,
        None,
        "textDocument/didOpen",
        json!({ "textDocument": { "uri": uri, "languageId": "jai", "version": 1, "text": RUNAWAY } }),
    );

    messages.extend(send(
        s,
        Some(2),
        "textDocument/documentSymbol",
        json!({ "textDocument": { "uri": uri } }),
    ));
    messages
}

#[test]
fn the_client_hears_of_a_limit_at_the_evaluation_that_hit_it() {
    let mut s = JsonSession::new(Limits::default(), test_support::lsp::environment());

    send(
        &mut s,
        Some(1),
        "initialize",
        json!({
            "capabilities": {},
            "initializationOptions": {
                "compileTime": { "evaluationBudget": 50_000, "limitNotices": true },
            },
        }),
    );
    send(&mut s, None, "initialized", json!({}));
    let uri = "file:///limit-notice/main.jai";
    let messages = open_runaway(&mut s, uri);
    let notices = limit_notices(&messages);

    assert_eq!(notices.len(), 1, "{messages:#?}");
    let params = &notices[0]["params"];

    assert_eq!(params["kind"], "budget");
    assert_eq!(params["uri"], uri);
    assert_eq!(params["range"]["start"]["line"], 1);
    let message = params["message"].as_str().unwrap();

    assert!(message.contains("(50000 steps)"), "{params}");
    // Raising the setting re-checks, and the evaluation no longer hits it.
    let after = send(
        &mut s,
        None,
        "workspace/didChangeConfiguration",
        json!({ "settings": { "jai": { "compileTime": { "evaluationBudget": 200_000 } } } }),
    );
    let notices = limit_notices(&after);

    assert_eq!(notices.len(), 1, "{after:#?}");
    assert!(
        notices[0]["params"]["message"]
            .as_str()
            .unwrap()
            .contains("(200000 steps)"),
        "{after:#?}"
    );
}

#[test]
fn a_client_that_did_not_ask_gets_no_limit_notice() {
    let mut s = JsonSession::new(Limits::default(), test_support::lsp::environment());

    send(
        &mut s,
        Some(1),
        "initialize",
        json!({
            "capabilities": {},
            "initializationOptions": { "compileTime": { "evaluationBudget": 50_000 } },
        }),
    );
    let messages = open_runaway(&mut s, "file:///limit-quiet/main.jai");

    assert_eq!(limit_notices(&messages).len(), 0, "{messages:#?}");
}

/// A build program that failed after the file it built was compiled never added the code it was
/// going to: the names that code would have declared are unknown, not missing.
#[test]
fn a_build_that_runs_out_of_steps_leaves_the_built_file_without_missing_names() {
    let build = "#import \"Compiler\";\n#run build();\nbuild :: () {\n    \
                 w := compiler_create_workspace(\"app\");\n    \
                 options := get_build_options(w);\n    options.output_type = .NO_OUTPUT;\n    \
                 set_build_options(options, w);\n    add_build_file(\"main.jai\", w);\n    \
                 compiler_begin_intercept(w);\n    LOOP {\n        \
                 message := compiler_wait_for_message();\n        \
                 if message.kind == .COMPLETE break;\n    }\n    compiler_end_intercept(w);\n    \
                 for 0..100000 {}\n    add_build_string(\"extra_value :: 41;\", w);\n}\n"
        .replace("LOOP", "while true");
    let main = "main :: () {\n    answer := extra_value + 1;\n    other := answer.missing;\n}\n";
    let (mut server, main) = with_compile_time(json!({ "evaluationBudget": 5_000 }))
        .project(&[
            ("first.jai", &build),
            ("main.jai", main),
            ("jacket.toml", "[project]\nentry = [\"first.jai\"]\n"),
        ])
        .open_disk("main.jai");
    let found = server.diagnostics(&main);

    assert_eq!(errors(found.clone()), [], "{found:#?}");
}

#[test]
fn the_limit_notice_comes_with_the_diagnostics_that_report_it() {
    let mut s = JsonSession::new(Limits::default(), test_support::lsp::environment());

    s.defer_publications(true);
    send(
        &mut s,
        Some(1),
        "initialize",
        json!({
            "capabilities": {},
            "initializationOptions": {
                "compileTime": { "evaluationBudget": 50_000, "limitNotices": true },
            },
        }),
    );
    send(&mut s, None, "initialized", json!({}));
    send(
        &mut s,
        None,
        "textDocument/didOpen",
        json!({ "textDocument": { "uri": "file:///limit-flush/main.jai", "languageId": "jai", "version": 1, "text": RUNAWAY } }),
    );
    // The step the transport takes once input is quiet: nothing else comes from the client.
    let messages: Vec<Value> = s
        .flush_publications_unless_interrupted()
        .unwrap()
        .iter()
        .map(|m| serde_json::from_str(m).unwrap())
        .collect();
    let reported = messages.iter().any(|m| {
        m["method"] == "textDocument/publishDiagnostics"
            && m["params"]["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .any(|d| d["message"].as_str().unwrap().contains("budget exhausted"))
    });

    assert!(reported, "{messages:#?}");
    assert_eq!(limit_notices(&messages).len(), 1, "{messages:#?}");
}
