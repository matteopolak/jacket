//! `jai/programs`, and unloading and reloading programs: what the VS Code status bar shows and
//! does.
use jai_language_server::{JsonSession, Limits};
use serde_json::{Value, json};
use test_support::lsp::{environment, project, uri_of};

fn send(json: &mut JsonSession, message: &Value) -> Vec<Value> {
    parse(json.handle_json(&message.to_string()).unwrap())
}

fn parse(out: Vec<String>) -> Vec<Value> {
    out.iter()
        .map(|m| serde_json::from_str(m).unwrap())
        .collect()
}

fn start(dir: &std::path::Path) -> JsonSession {
    let mut json = JsonSession::with_environment(Limits::default(), environment());

    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "capabilities": {},
            "initializationOptions": {"programStatus": true},
            "workspaceFolders": [{"uri": uri_of(dir).as_str(), "name": "w"}]}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );
    json
}

/// The transport's idle loop to its end: every message sent meanwhile.
fn settle(json: &mut JsonSession) -> Vec<Value> {
    let mut out = Vec::new();

    for _ in 0..500 {
        out.extend(parse(json.program_status().unwrap()));

        if !json.has_background_work() {
            out.extend(parse(json.program_status().unwrap()));
            return out;
        }

        out.extend(parse(json.background_work().unwrap()));
    }

    panic!("background work never ended");
}

fn statuses(messages: &[Value]) -> Vec<&Value> {
    messages
        .iter()
        .filter(|m| m["method"] == "jai/programs")
        .map(|m| &m["params"])
        .collect()
}

/// The errors last published for the closed file `name`.
fn errors_of(messages: &[Value], name: &str) -> Option<usize> {
    messages
        .iter()
        .rev()
        .find(|m| {
            m["method"] == "textDocument/publishDiagnostics"
                && m["params"]["uri"]
                    .as_str()
                    .is_some_and(|u| u.ends_with(&format!("/{name}")))
        })
        .map(|m| {
            m["params"]["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|d| d["severity"] == 1)
                .count()
        })
}

const FILES: &[(&str, &str)] = &[
    ("jacket.toml", "[project]\nentry = [\"a.jai\", \"b.jai\"]\n"),
    ("a.jai", "main :: () {}\n"),
    ("b.jai", "main :: () { x: int = \"no\"; }\n"),
];

#[test]
fn reports_the_programs_and_when_checking_ends() {
    let dir = project("programs", FILES);
    let mut json = start(dir.path());
    let out = settle(&mut json);
    let shown = statuses(&out);
    let last = shown.last().expect("a status was sent");

    assert!(shown.iter().any(|s| s["checking"] == true), "{shown:?}");
    assert_eq!(last["checking"], false);
    let uris: Vec<&str> = last["programs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["uri"].as_str().unwrap())
        .collect();

    assert_eq!(uris.len(), 2, "{last}");
    assert!(uris[0].ends_with("/a.jai") && uris[1].ends_with("/b.jai"));
    assert!(
        last["programs"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["unloaded"] == false)
    );
    // Nothing changed: nothing is sent again.
    assert!(json.program_status().unwrap().is_empty());
}

#[test]
fn reports_the_stdlib_folder_so_the_editor_can_protect_it() {
    let dir = project("stdlib-root", FILES);
    let mut json = start(dir.path());
    let out = settle(&mut json);
    let shown = statuses(&out);
    let last = shown.last().expect("a status was sent");
    let uri = last["stdlib"].as_str().expect("the stdlib is reported");

    assert!(
        uri.starts_with("file://") && uri.ends_with("/stdlib"),
        "{last}"
    );
}

#[cfg(any(target_os = "linux", target_vendor = "apple", windows))]
#[test]
fn reports_the_resident_memory_without_resending_for_it_alone() {
    let dir = project("memory", FILES);
    let mut json = start(dir.path());
    let out = settle(&mut json);
    let shown = statuses(&out);

    assert!(
        shown
            .iter()
            .all(|s| s["memory"].as_u64().unwrap() > 1 << 20),
        "{shown:?}"
    );
    // The memory moved since, but nothing else did.
    assert!(json.program_status().unwrap().is_empty());
}

#[test]
fn unloading_a_program_stops_its_checks_until_it_is_reloaded() {
    let dir = project("unload", FILES);
    let b = uri_of(&dir.path().join("b.jai"));
    let mut json = start(dir.path());
    let out = settle(&mut json);

    assert_eq!(errors_of(&out, "b.jai"), Some(1), "checked before");

    let (compiles, _) = json.compile_counts();
    let mut out = send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "jai/unloadProgram", "params": {"uri": b.as_str()}}),
    );

    out.extend(settle(&mut json));

    assert_eq!(errors_of(&out, "b.jai"), Some(0), "its diagnostics go");
    assert_eq!(
        json.compile_counts().0,
        compiles,
        "nothing is compiled for it"
    );
    let last = statuses(&out).last().copied().cloned().unwrap();

    assert_eq!(last["programs"][1]["unloaded"], true, "{last}");
    assert_eq!(last["programs"][0]["unloaded"], false);

    let mut out = send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "jai/reloadPrograms", "params": {"uri": b.as_str()}}),
    );

    out.extend(settle(&mut json));

    assert_eq!(errors_of(&out, "b.jai"), Some(1), "checked again");
    assert_eq!(
        statuses(&out).last().unwrap()["programs"][1]["unloaded"],
        false
    );
}

#[test]
fn reloading_all_reads_files_changed_without_a_notification() {
    let dir = project("reload", FILES);
    let mut json = start(dir.path());
    let out = settle(&mut json);

    assert_eq!(errors_of(&out, "b.jai"), Some(1));
    std::fs::write(dir.path().join("b.jai"), "main :: () { x: int = 1; }\n").unwrap();

    let mut out = send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "jai/reloadPrograms", "params": {}}),
    );

    out.extend(settle(&mut json));

    assert_eq!(errors_of(&out, "b.jai"), Some(0));
}

#[test]
fn a_reload_needs_a_file_uri() {
    let dir = project("bad", FILES);
    let mut json = start(dir.path());
    let out = send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "jai/unloadProgram", "params": {}}),
    );

    assert!(
        out.iter().any(|m| m["method"] == "window/logMessage"
            && m["params"]["message"]
                .as_str()
                .is_some_and(|t| t.contains("jai/unloadProgram needs a file `uri`"))),
        "{out:?}"
    );
}

#[test]
fn an_unloaded_program_no_longer_checks_an_open_file_it_shares() {
    let dir = project(
        "shared",
        &[
            ("jacket.toml", "[project]\nentry = [\"a.jai\", \"b.jai\"]\n"),
            (
                "a.jai",
                "#load \"shared.jai\";\ng :: () {}\nmain :: () { f(); }\n",
            ),
            ("b.jai", "#load \"shared.jai\";\nmain :: () { f(); }\n"),
            ("shared.jai", "f :: () { g(); }\n"),
        ],
    );
    let shared = uri_of(&dir.path().join("shared.jai"));
    let b = uri_of(&dir.path().join("b.jai"));
    let mut json = start(dir.path());

    settle(&mut json);
    let mut out = send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {
            "uri": shared.as_str(), "languageId": "jai", "version": 1,
            "text": "f :: () { g(); }\n"}}}),
    );

    out.extend(parse(json.flush_publications().unwrap()));

    assert_eq!(
        errors_of(&out, "shared.jai"),
        Some(1),
        "b.jai has no `g`: {out:?}"
    );

    let mut out = send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "jai/unloadProgram", "params": {"uri": b.as_str()}}),
    );

    out.extend(parse(json.flush_publications().unwrap()));

    assert_eq!(errors_of(&out, "shared.jai"), Some(0), "{out:?}");
}

/// With no `jacket.toml`, a `main.jai` in a subfolder is a program of its own unless another
/// entry loads it; a nested `jacket.toml` governs its own tree, so a `main.jai` it does not
/// name is not one.
#[test]
fn subfolder_entries_are_programs_unless_loaded_or_configured() {
    let dir = project(
        "subfolder-programs",
        &[
            ("gen/main.jai", "#load \"part.jai\";\nmain :: () {}\n"),
            ("gen/part.jai", "part :: () {}\n"),
            ("examples/basics/main.jai", "main :: () {}\n"),
            ("examples/loaded/main.jai", "loaded :: () {}\n"),
            (
                "examples/loader/first.jai",
                "#load \"../loaded/main.jai\";\n",
            ),
            ("helper.jai", "helper :: () {}\n"),
            ("owned/jacket.toml", "[project]\nentry = [\"app.jai\"]\n"),
            ("owned/app.jai", "app :: () {}\n"),
            ("owned/main.jai", "main :: () {}\n"),
        ],
    );
    let mut json = start(dir.path());
    let out = settle(&mut json);
    let last = statuses(&out).last().copied().expect("a status was sent");
    let mut names: Vec<String> = last["programs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let uri = p["uri"].as_str().unwrap();

            uri.split("/subfolder-programs").last().unwrap().to_string()
        })
        .collect();

    names.sort();
    let tails: Vec<&str> = names
        .iter()
        .map(|n| n.rsplit_once("jailsp-").map_or(n.as_str(), |(_, t)| t))
        .collect();

    assert!(
        tails.iter().any(|t| t.ends_with("/gen/main.jai")),
        "{names:?}"
    );
    assert!(
        tails
            .iter()
            .any(|t| t.ends_with("/examples/basics/main.jai")),
        "{names:?}"
    );
    assert!(
        tails
            .iter()
            .any(|t| t.ends_with("/examples/loader/first.jai")),
        "{names:?}"
    );
    assert!(
        !tails
            .iter()
            .any(|t| t.ends_with("/examples/loaded/main.jai")),
        "{names:?}"
    );
    assert!(
        !tails.iter().any(|t| t.ends_with("/owned/main.jai")),
        "{names:?}"
    );
    assert!(
        !tails.iter().any(|t| t.ends_with("/helper.jai")),
        "{names:?}"
    );
}

#[test]
fn reports_the_indexing_progress_and_drops_it_when_indexing_ends() {
    let dir = project("programs_progress", FILES);
    let mut json = start(dir.path());
    let out = settle(&mut json);
    let shown = statuses(&out);
    let progress: Vec<&Value> = shown
        .iter()
        .map(|s| &s["progress"])
        .filter(|p| !p.is_null())
        .collect();

    assert!(!progress.is_empty(), "progress was sent: {shown:?}");
    assert!(
        progress
            .iter()
            .all(|p| p["total"].as_u64() >= p["finished"].as_u64()
                && p["percentage"].as_u64() <= Some(100)),
        "{progress:?}"
    );
    let percentages: Vec<u64> = progress
        .iter()
        .map(|p| p["percentage"].as_u64().unwrap())
        .collect();

    assert!(
        percentages.windows(2).all(|w| w[0] <= w[1]),
        "{percentages:?}"
    );
    assert!(shown.last().unwrap()["progress"].is_null());
}
