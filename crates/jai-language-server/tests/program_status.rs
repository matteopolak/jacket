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
    let mut json = JsonSession::new(Limits::default(), environment());

    json.set_progress_delay(std::time::Duration::ZERO);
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

        assert_busy_while_work_waits(&out);
        out.extend(parse(json.background_work().unwrap()));
    }

    panic!("background work never ended");
}

/// Work is queued, so the editor was last told the server is busy: it is never shown idle between
/// one program's checks and the next.
fn assert_busy_while_work_waits(sent: &[Value]) {
    let last = statuses(sent).last().map(|s| s["checking"].clone());

    assert!(
        last.is_none_or(|checking| checking == true),
        "background work is queued but the last status said idle"
    );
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
fn reports_the_footprint_and_resident_memory_without_resending_for_them_alone() {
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
    assert!(
        shown
            .iter()
            .all(|s| s["memoryResident"].as_u64().unwrap() > 1 << 20),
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
            ("Mods/Toml/module.jai", "#load \"build.jai\";\n"),
            ("Mods/Toml/build.jai", "Toml_Value :: struct {}\n"),
            ("Mods/Toml/deep/main.jai", "deep :: () {}\n"),
            ("jacket.toml", "[workspace]\nmodules = [\"stdlib\"]\n"),
            ("stdlib/Loose/first.jai", "loose :: () {}\n"),
            ("modules/Dep/main.jai", "dep :: () {}\n"),
            ("Loose/module.jai", "#load \"../Elsewhere/first.jai\";\n"),
            ("Elsewhere/first.jai", "elsewhere :: () {}\n"),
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
        !tails.iter().any(|t| t.contains("/Mods/")
            || t.contains("/Elsewhere/")
            || t.contains("/stdlib/")
            || t.contains("/modules/")),
        "a module's files are not programs: {names:?}"
    );
    assert!(
        !tails.iter().any(|t| t.ends_with("/helper.jai")),
        "{names:?}"
    );
}

/// A folder with a `jacket.toml` that names an entry is a program of the workspace from the start,
/// before any of its files is open.
#[test]
fn configured_projects_below_the_workspace_are_programs_before_their_files_open() {
    let dir = project(
        "configured-programs",
        &[
            (
                "games/hello/jacket.toml",
                "[project]\nentry = [\"play.jai\"]\n",
            ),
            ("games/hello/play.jai", "main :: () {}\n"),
            ("games/other/jacket.toml", "[lint]\nmax-nesting = 3\n"),
            ("games/other/main.jai", "main :: () {}\n"),
        ],
    );
    let mut json = start(dir.path());
    let out = settle(&mut json);
    let last = statuses(&out).last().copied().expect("a status was sent");
    let names: Vec<String> = last["programs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["uri"].as_str().unwrap().to_string())
        .collect();

    assert!(
        names.iter().any(|n| n.ends_with("/games/hello/play.jai")),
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
                && p["percentage"].as_u64().unwrap_or(0) <= 100
                && p["message"].is_string()),
        "{progress:?}"
    );
    let percentages: Vec<u64> = progress
        .iter()
        .filter_map(|p| p["percentage"].as_u64())
        .collect();

    assert!(
        percentages.windows(2).all(|w| w[0] <= w[1]),
        "{percentages:?}"
    );
    assert!(shown.last().unwrap()["progress"].is_null());
}

/// The transport's idle loop with compiles on workers: a step that left a compile on one
/// waits for it to land.
fn settle_on_workers(json: &mut JsonSession, landed: &std::sync::mpsc::Receiver<()>) -> Vec<Value> {
    let mut out = Vec::new();

    for _ in 0..2000 {
        out.extend(parse(json.program_status().unwrap()));

        while landed.try_recv().is_ok() {
            out.extend(parse(json.compiles_landed().unwrap()));
        }

        if json.background_waits_for_workers() || json.scanning() || json.parsing() {
            if landed
                .recv_timeout(std::time::Duration::from_secs(60))
                .is_ok()
            {
                out.extend(parse(json.compiles_landed().unwrap()));
            }

            continue;
        }

        if !json.has_background_work() {
            out.extend(parse(json.program_status().unwrap()));

            // Busy with nothing to do here: the transport waits for a worker to be done.
            let busy = statuses(&out)
                .last()
                .is_some_and(|status| status["checking"] == true);

            if busy
                && landed
                    .recv_timeout(std::time::Duration::from_secs(20))
                    .is_ok()
            {
                out.extend(parse(json.compiles_landed().unwrap()));
                continue;
            }

            return out;
        }

        assert_busy_while_work_waits(&out);
        out.extend(parse(json.background_work().unwrap()));
    }

    panic!("background work never ended");
}

/// Many programs checked back to back, on the thread and on workers: the editor sees one busy
/// state, then one idle, never an idle between one program and the next, and the progress
/// counts programs.
#[test]
fn several_programs_check_as_one_busy_state() {
    let entries: Vec<String> = (0..6).map(|i| format!("\"p{i}.jai\"")).collect();
    let manifest = format!("[project]\nentry = [{}]\n", entries.join(", "));
    let mut files = vec![("jacket.toml".to_string(), manifest)];

    for i in 0..6 {
        files.push((
            format!("p{i}.jai"),
            format!("main :: () {{ x: int = {i}; }}\n"),
        ));
    }

    let borrowed: Vec<(&str, &str)> = files
        .iter()
        .map(|(n, c)| (n.as_str(), c.as_str()))
        .collect();

    for workers in [false, true] {
        let dir = project("one_busy_state", &borrowed);
        let (wake, landed) = std::sync::mpsc::channel();
        let mut json = JsonSession::new(Limits::default(), environment());

        json.set_progress_delay(std::time::Duration::ZERO);

        if workers {
            json.compile_on_workers(std::sync::Arc::new(move || {
                let _ = wake.send(());
            }));
        }

        send(
            &mut json,
            &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
                "capabilities": {},
                "initializationOptions": {"programStatus": true},
                "workspaceFolders": [{"uri": uri_of(dir.path()).as_str(), "name": "w"}]}}),
        );
        send(
            &mut json,
            &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
        );
        let settled = |json: &mut JsonSession| {
            if workers {
                settle_on_workers(json, &landed)
            } else {
                settle(json)
            }
        };
        let set = |json: &mut JsonSession, choice: &str| {
            send(
                json,
                &json!({"jsonrpc": "2.0", "method": "jai/setIndexing", "params": {"indexing": choice}}),
            );
        };

        // The first open: only the open files are checked, until the question is answered.
        set(&mut json, "open");
        settled(&mut json);
        set(&mut json, "programs");
        let out = settled(&mut json);
        let shown = statuses(&out);
        let flags: Vec<bool> = shown
            .iter()
            .map(|s| s["checking"].as_bool().unwrap())
            .collect();
        let flips = flags.windows(2).filter(|w| w[0] != w[1]).count();

        assert_eq!(flags.last(), Some(&false), "workers {workers}: {flags:?}");
        assert!(
            flips <= 1,
            "workers {workers}: busy then idle once, not {flags:?}"
        );
        assert!(
            shown.iter().any(|s| !s["progress"].is_null()),
            "workers {workers}: progress was sent"
        );
    }
}

/// Without `[project] entry`, a `build.jai` a module's `module.jai` loads is part of the
/// module: only the top-level `build.jai` is a program, and the module's file is checked with
/// the names its module defines.
#[test]
fn a_module_files_build_jai_is_not_a_program() {
    let dir = project(
        "module-build",
        &[
            ("jacket.toml", "[lint]\n"),
            ("build.jai", "main :: () {}\n"),
            (
                "lib/module.jai",
                "#load \"build.jai\";\nThing :: struct { n: int; }\n",
            ),
            ("lib/build.jai", "make :: () -> Thing { return .{}; }\n"),
        ],
    );
    let mut json = start(dir.path());
    let out = settle(&mut json);
    let last = statuses(&out).last().copied().expect("a status was sent");
    let programs: Vec<&str> = last["programs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["uri"].as_str().unwrap())
        .collect();

    assert_eq!(programs.len(), 1, "{programs:?}");
    assert!(!programs[0].contains("/lib/"), "{programs:?}");
    assert!(
        errors_of(&out, "lib/build.jai").is_none_or(|n| n == 0),
        "{out:?}"
    );
}

#[test]
fn the_status_is_made_while_an_opened_file_is_still_parsing() {
    let dir = project(
        "status-while-parsing",
        &[
            ("jacket.toml", "[lint]\n"),
            ("main.jai", "main :: () {}\n"),
            ("other.jai", "other :: () {}\n"),
        ],
    );
    let mut json = JsonSession::new(Limits::default(), environment());

    json.compile_on_workers(std::sync::Arc::new(|| {}));
    json.defer_publications(true);
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "capabilities": {},
            "initializationOptions": {"programStatus": true},
            "workspaceFolders": [{"uri": uri_of(dir.path()).as_str(), "name": "w"}]}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );
    let uri = uri_of(&dir.path().join("main.jai")).as_str().to_string();

    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri, "languageId": "jai", "version": 1,
                "text": "main :: () {}\n"}}}),
    );
    assert!(json.parsing(), "the parse is on a thread");

    // The programs are found from the documents, which wait for their parse.
    let status = parse(json.program_status().unwrap());

    assert!(
        statuses(&status).iter().all(|s| s["checking"] == true),
        "{status:?}"
    );
}
