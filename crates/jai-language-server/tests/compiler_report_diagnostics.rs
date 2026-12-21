//! A `compiler_report` in a `#run` is an error on the `#run`, with the call that made it as
//! related information and as a hint of its own.
#![cfg(all(
    any(target_os = "macos", target_os = "linux"),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
use jai_language_server::{JsonSession, Limits};
use test_support::lsp::{environment, uri};

fn published(text: &str) -> Vec<serde_json::Value> {
    let mut json = JsonSession::new(Limits::default(), environment());
    let mut send = |message: serde_json::Value| -> Vec<serde_json::Value> {
        json.handle_json(&message.to_string())
            .unwrap()
            .iter()
            .map(|m| serde_json::from_str(m).unwrap())
            .collect()
    };

    send(
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {"capabilities": {}}}),
    );
    let messages = send(
        serde_json::json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri().as_str(), "languageId": "jai", "version": 1, "text": text}}}),
    );
    let last = messages
        .iter()
        .rfind(|m| m["params"]["uri"] == uri().as_str())
        .unwrap_or_else(|| panic!("{messages:#?}"));

    last["params"]["diagnostics"].as_array().unwrap().clone()
}

fn range(d: &serde_json::Value) -> (u64, u64, u64, u64) {
    let r = &d["range"];

    (
        r["start"]["line"].as_u64().unwrap(),
        r["start"]["character"].as_u64().unwrap(),
        r["end"]["line"].as_u64().unwrap(),
        r["end"]["character"].as_u64().unwrap(),
    )
}

#[test]
fn an_unlocated_report_is_an_error_on_the_run_and_a_hint_on_the_call() {
    let text = "#import \"Compiler\";\nbuild :: () {\n    compiler_report(\"something is wrong\");\n}\n#run,stallable build();\nmain :: () {}\n";
    let all = published(text);
    let errors: Vec<_> = all.iter().filter(|d| d["severity"] == 1).collect();
    let hints: Vec<_> = all.iter().filter(|d| d["severity"] == 4).collect();

    assert_eq!(errors.len(), 1, "{all:#?}");
    assert_eq!(hints.len(), 1, "{all:#?}");
    let (error, hint) = (errors[0], hints[0]);

    // The error covers the directive; the hint covers the call.
    assert_eq!(range(error), (4, 0, 4, 22), "{error}");
    assert_eq!(range(hint), (2, 4, 2, 41), "{hint}");
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("compile-time code reported an error: something is wrong"),
        "{error}"
    );
    let related = &error["relatedInformation"][0];

    assert_eq!(related["message"], "reported by the metaprogram here");
    assert_eq!(related["location"]["uri"], uri().as_str());
    assert_eq!(related["location"]["range"], hint["range"]);
    assert!(
        hint["message"]
            .as_str()
            .unwrap()
            .contains("something is wrong"),
        "{hint}"
    );
    assert_eq!(
        hint["relatedInformation"][0]["location"]["range"],
        error["range"]
    );
}

#[test]
fn a_report_that_names_a_place_is_an_error_there() {
    let text = "#import \"Compiler\";\nbuild :: () {\n    compiler_report(\"named place\", .{ fully_pathed_filename = #file, line_number = 6, character_number = 1 });\n}\n#run build();\nmain :: () {}\n";
    let all = published(text);
    let errors: Vec<_> = all.iter().filter(|d| d["severity"] == 1).collect();

    assert_eq!(errors.len(), 1, "{all:#?}");
    assert_eq!(range(errors[0]).0, 5, "{}", errors[0]);
    assert_eq!(errors[0]["message"], "named place");
}

/// `build` reports once in each mode at line 7 of the program, then once more without a place.
fn reports(mode: &str, rest: &str) -> String {
    format!(
        "#import \"Compiler\";\nbuild :: () {{\n    compiler_report(\"first\", .{{ fully_pathed_filename = #file, line_number = 7, character_number = 1 }}, .{mode});\n    compiler_report(\"second\", .{{ fully_pathed_filename = #file, line_number = 8, character_number = 1 }}, .{mode});\n}}\n#run build();\n{rest}main :: () {{}}\n"
    )
}

fn of_severity(all: &[serde_json::Value], severity: u64) -> Vec<&serde_json::Value> {
    all.iter().filter(|d| d["severity"] == severity).collect()
}

#[test]
fn a_warning_reported_at_a_place_is_a_warning_there() {
    let all = published(&reports("WARNING", "\n"));
    let found = of_severity(&all, 2);
    let ours: Vec<_> = found
        .iter()
        .filter(|d| d["message"] == "first" || d["message"] == "second")
        .collect();

    assert_eq!(ours.len(), 2, "{all:#?}");
    assert_eq!(range(ours[0]).0, 6, "{}", ours[0]);
    assert_eq!(range(ours[1]).0, 7, "{}", ours[1]);
    assert!(of_severity(&all, 1).is_empty(), "{all:#?}");
}

#[test]
fn an_info_report_is_information_at_its_place() {
    let all = published(&reports("INFO", "\n"));
    let found = of_severity(&all, 3);

    assert_eq!(found.len(), 2, "{all:#?}");
    assert_eq!(range(found[0]).0, 6);
    assert_eq!(found[0]["message"], "first");
    assert!(of_severity(&all, 1).is_empty(), "{all:#?}");
}

#[test]
fn a_continuable_error_is_an_error_and_the_run_goes_on() {
    let all = published(&reports("ERROR_CONTINUABLE", "\n"));
    let found = of_severity(&all, 1);

    // Both reports show: the first did not stop the code that made the second.
    assert_eq!(found.len(), 2, "{all:#?}");
    assert_eq!(range(found[0]).0, 6);
    assert_eq!(found[0]["message"], "first");
    assert_eq!(range(found[1]).0, 7);
    assert_eq!(found[1]["message"], "second");
}

#[test]
fn a_warning_without_a_place_is_a_warning_at_the_call() {
    let text = "#import \"Compiler\";\nbuild :: () {\n    compiler_report(\"no place\", mode = .WARNING);\n}\n#run build();\nmain :: () {}\n";
    let all = published(text);
    let found = of_severity(&all, 2);

    assert_eq!(found.len(), 1, "{all:#?}");
    // With no place named a report is where `compiler_report` was called.
    assert_eq!(range(found[0]).0, 2, "{}", found[0]);
    assert_eq!(range(found[0]).2, 2, "{}", found[0]);
    assert!(
        found[0]["message"].as_str().unwrap().contains("no place"),
        "{}",
        found[0]
    );
}

#[test]
fn a_report_with_an_empty_place_is_on_the_run_that_made_it() {
    let text = "#import \"Compiler\";\nbuild :: () {\n    compiler_report(\"nowhere\", .{}, .WARNING);\n}\n#run build();\nmain :: () {}\n";
    let all = published(text);
    let found = of_severity(&all, 2);

    assert_eq!(found.len(), 1, "{all:#?}");
    assert_eq!(range(found[0]), (4, 0, 4, 12), "{}", found[0]);
    assert!(
        found[0]["message"]
            .as_str()
            .unwrap()
            .contains("compile-time code reported a warning: nowhere"),
        "{}",
        found[0]
    );
}
