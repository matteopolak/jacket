//! Closed-file diagnostics from background indexing follow changes to the project's graph: a
//! `#load` added on disk, files created or deleted, and a changed `jacket.toml` entry.
use std::path::Path;

use jai_language_server::{JsonSession, Limits};
use serde_json::{Value, json};
use test_support::lsp::{environment, project, settle, uri_of};

const MAIN: &str = "#import \"Basic\";\n#load \"a.jai\";\nmain :: () { use_it(); }\n";

const BOTH: &str =
    "#import \"Basic\";\n#load \"a.jai\";\n#load \"b.jai\";\nmain :: () { use_it(); }\n";

const A: &str = "use_it :: () { x := helper(); print(\"%\\n\", x); }\n";
const B: &str = "helper :: () -> int { return 1; }\n";

fn send(json: &mut JsonSession, message: &Value) -> Vec<Value> {
    json.handle_json(&message.to_string())
        .unwrap()
        .iter()
        .map(|m| serde_json::from_str(m).unwrap())
        .collect()
}

fn start(folder: &Path) -> JsonSession {
    let mut json = JsonSession::new(Limits::default(), environment());

    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "capabilities": {"textDocument": {"diagnostic": {}}},
            "workspaceFolders": [{"uri": uri_of(folder).as_str(), "name": "w"}]}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );
    json
}

/// The error messages the workspace pull reports for `file`; `None` when it reports no entry.
fn closed_errors(json: &mut JsonSession, file: &Path) -> Option<Vec<String>> {
    let reply = send(
        json,
        &json!({"jsonrpc": "2.0", "id": 2, "method": "workspace/diagnostic",
            "params": {"previousResultIds": []}}),
    );
    let uri = uri_of(file);

    reply[0]["result"]["items"]
        .as_array()?
        .iter()
        .find(|item| item["uri"] == uri.as_str())
        .map(|item| {
            item["items"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|d| d["severity"] == 1)
                .map(|d| d["message"].as_str().unwrap().to_string())
                .collect()
        })
}

fn watched(json: &mut JsonSession, file: &Path, kind: u32) {
    send(
        json,
        &json!({"jsonrpc": "2.0", "method": "workspace/didChangeWatchedFiles", "params": {
            "changes": [{"uri": uri_of(file).as_str(), "type": kind}]}}),
    );
}

#[test]
fn a_load_added_on_disk_reaches_closed_file_diagnostics() {
    let dir = project(
        "indexed-add-load",
        &[("main.jai", MAIN), ("a.jai", A), ("b.jai", B)],
    );
    let a = dir.join("a.jai");
    let mut json = start(&dir);

    settle::background(&mut json);
    let before = closed_errors(&mut json, &a).expect("a.jai is part of the program");

    assert!(!before.is_empty(), "helper is unknown: {before:?}");
    let main = dir.join("main.jai");

    std::fs::write(&main, BOTH).unwrap();
    watched(&mut json, &main, 2);
    settle::background(&mut json);
    assert_eq!(closed_errors(&mut json, &a), Some(Vec::new()));
}

#[test]
fn a_file_created_then_deleted_reaches_closed_file_diagnostics() {
    let dir = project("indexed-create", &[("main.jai", BOTH), ("a.jai", A)]);
    let a = dir.join("a.jai");
    let mut json = start(&dir);

    settle::background(&mut json);
    assert_ne!(closed_errors(&mut json, &a), Some(Vec::new()));
    let b = dir.join("b.jai");

    std::fs::write(&b, B).unwrap();
    watched(&mut json, &b, 1);
    settle::background(&mut json);
    assert_eq!(closed_errors(&mut json, &a), Some(Vec::new()));
    std::fs::remove_file(&b).unwrap();
    watched(&mut json, &b, 3);
    settle::background(&mut json);
    assert_ne!(closed_errors(&mut json, &a), Some(Vec::new()));
}

#[test]
fn a_changed_toml_entry_reaches_closed_file_diagnostics() {
    let dir = project(
        "indexed-toml",
        &[
            ("jacket.toml", "[project]\nentry = [\"first.jai\"]\n"),
            ("first.jai", MAIN),
            ("second.jai", BOTH),
            ("a.jai", A),
            ("b.jai", B),
        ],
    );
    let a = dir.join("a.jai");
    let mut json = start(&dir);

    settle::background(&mut json);
    assert_ne!(closed_errors(&mut json, &a), Some(Vec::new()));
    let toml = dir.join("jacket.toml");

    std::fs::write(&toml, "[project]\nentry = [\"second.jai\"]\n").unwrap();
    watched(&mut json, &toml, 2);
    settle::background(&mut json);
    assert_eq!(closed_errors(&mut json, &a), Some(Vec::new()));
}

#[test]
fn a_file_loaded_by_two_entries_reports_errors_from_either_program() {
    // `x.jai` is fine under `one.jai`, which defines `helper`, and broken under `two.jai`.
    let dir = project(
        "indexed-two-entries",
        &[
            (
                "jacket.toml",
                "[project]\nentry = [\"one.jai\", \"two.jai\"]\n",
            ),
            (
                "one.jai",
                "#import \"Basic\";\nhelper :: () -> int { return 1; }\n#load \"x.jai\";\nmain :: () { use_it(); }\n",
            ),
            (
                "two.jai",
                "#import \"Basic\";\n#load \"x.jai\";\nmain :: () { use_it(); }\n",
            ),
            ("x.jai", A),
        ],
    );
    let x = dir.join("x.jai");
    let mut json = start(&dir);

    settle::background(&mut json);
    let errors = closed_errors(&mut json, &x).expect("x.jai is part of both programs");

    assert!(!errors.is_empty(), "two.jai has no helper: {errors:?}");
}

fn open_and_pull(json: &mut JsonSession, file: &Path, text: &str) -> Value {
    send(
        json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri_of(file).as_str(), "languageId": "jai",
                "version": 1, "text": text}}}),
    );
    let mut reply = send(
        json,
        &json!({"jsonrpc": "2.0", "id": 9, "method": "textDocument/diagnostic",
            "params": {"textDocument": {"uri": uri_of(file).as_str()}}}),
    );
    reply.remove(0)["result"].clone()
}

/// A file indexed while closed, then opened with the same text, reports what a server that
/// opened it from the start reports: the warning about a `#load` nothing can read included.
#[test]
fn opening_an_indexed_file_keeps_its_unreadable_load_warning() {
    let main = "#import \"Basic\";\n#load \"gone.jai\";\nmain :: () {}\n";
    let dir = project(
        "indexed-open-warning",
        &[("main.jai", main), ("gone.jai", "gone :: () {}\n")],
    );
    let path = dir.join("main.jai");
    let mut json = start(&dir);

    settle::background(&mut json);
    let gone = dir.join("gone.jai");

    std::fs::remove_file(&gone).unwrap();
    watched(&mut json, &gone, 3);
    settle::background(&mut json);
    let opened = open_and_pull(&mut json, &path, main);
    let mut cold = start(&dir);
    let fresh = open_and_pull(&mut cold, &path, main);

    settle::background(&mut cold);
    assert_eq!(opened["items"], fresh["items"]);
}

fn error_messages(report: &Value) -> Vec<String> {
    report["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["severity"] == 1)
        .map(|d| d["message"].as_str().unwrap().to_string())
        .collect()
}

fn pull(json: &mut JsonSession, file: &Path) -> Value {
    let mut reply = send(
        json,
        &json!({"jsonrpc": "2.0", "id": 10, "method": "textDocument/diagnostic",
            "params": {"textDocument": {"uri": uri_of(file).as_str()}}}),
    );
    reply.remove(0)["result"].clone()
}

/// An open file that two entries load is checked under both, also when the indexed snapshot
/// does not cover it (before indexing, or after an edit): what only the second program finds
/// wrong still shows, and what both find wrong shows once.
#[test]
fn an_open_file_loaded_by_two_entries_reports_errors_from_either_program() {
    let dir = project(
        "open-two-entries",
        &[
            (
                "jacket.toml",
                "[project]\nentry = [\"one.jai\", \"two.jai\"]\n",
            ),
            (
                "one.jai",
                "#import \"Basic\";\nhelper :: () -> int { return 1; }\n#load \"x.jai\";\nmain :: () { use_it(); }\n",
            ),
            (
                "two.jai",
                "#import \"Basic\";\n#load \"x.jai\";\nmain :: () { use_it(); }\n",
            ),
            ("x.jai", A),
        ],
    );
    let x = dir.join("x.jai");
    let mut json = start(&dir);

    // The first pull has the compile of the program the file is checked in; what the other
    // program finds comes with the pull the finished lints ask for.
    open_and_pull(&mut json, &x, A);
    settle::background(&mut json);
    let opened = pull(&mut json, &x);

    assert_eq!(error_messages(&opened).len(), 1, "{opened:?}");
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
            "textDocument": {"uri": uri_of(&x).as_str(), "version": 2},
            "contentChanges": [{"text": format!("{A}\n")}]}}),
    );
    pull(&mut json, &x);
    settle::background(&mut json);
    let edited = pull(&mut json, &x);

    assert_eq!(error_messages(&edited).len(), 1, "{edited:?}");
}

/// `(severity, code)` of everything the workspace pull reports for `file`.
fn closed_codes(json: &mut JsonSession, file: &Path) -> Option<Vec<(u64, String)>> {
    let reply = send(
        json,
        &json!({"jsonrpc": "2.0", "id": 3, "method": "workspace/diagnostic",
            "params": {"previousResultIds": []}}),
    );
    let uri = uri_of(file);

    reply[0]["result"]["items"]
        .as_array()?
        .iter()
        .find(|item| item["uri"] == uri.as_str())
        .map(|item| {
            item["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|d| {
                    (
                        d["severity"].as_u64().unwrap(),
                        d["code"].as_str().unwrap().to_string(),
                    )
                })
                .collect()
        })
}

fn is_noted(codes: &[(u64, String)]) -> bool {
    codes.contains(&(3, "not-in-program".to_string()))
}

fn open_codes(json: &mut JsonSession, file: &Path, text: &str) -> Vec<(u64, String)> {
    open_and_pull(json, file, text)["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["severity"].as_u64().unwrap(),
                d["code"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

/// A file no entry reaches is said to be in no program, and is not checked as one: the names
/// it takes from elsewhere are not reported as unknown.
#[test]
fn a_closed_file_no_entry_reaches_is_noted_without_false_errors() {
    let loose = "uses_elsewhere :: () { x := helper(); print(\"%\\n\", x); }\n";
    let dir = project(
        "unreached-closed",
        &[
            ("main.jai", MAIN),
            ("a.jai", A),
            ("b.jai", B),
            ("loose.jai", loose),
        ],
    );
    let mut json = start(&dir);

    settle::background(&mut json);
    let codes = closed_codes(&mut json, &dir.join("loose.jai")).expect("loose.jai is reported");

    assert_eq!(codes, vec![(3, "not-in-program".to_string())]);
    let reached = closed_codes(&mut json, &dir.join("a.jai")).expect("a.jai is reported");

    assert!(!is_noted(&reached), "{reached:?}");
}

#[test]
fn a_closed_file_no_entry_reaches_still_reports_its_syntax_errors() {
    let dir = project(
        "unreached-syntax",
        &[
            ("main.jai", MAIN),
            ("a.jai", A),
            ("b.jai", B),
            ("loose.jai", "oops :: (\n"),
        ],
    );
    let mut json = start(&dir);

    settle::background(&mut json);
    let codes = closed_codes(&mut json, &dir.join("loose.jai")).unwrap();

    assert!(is_noted(&codes), "{codes:?}");
    assert!(
        codes.iter().any(|(severity, _)| *severity == 1),
        "{codes:?}"
    );
}

#[test]
fn a_load_added_to_an_entry_takes_the_note_away() {
    let dir = project(
        "unreached-load-added",
        &[("main.jai", MAIN), ("a.jai", A), ("b.jai", B)],
    );
    let mut json = start(&dir);

    settle::background(&mut json);
    let before = closed_codes(&mut json, &dir.join("b.jai")).unwrap();

    assert!(is_noted(&before), "{before:?}");
    let main = dir.join("main.jai");

    std::fs::write(&main, BOTH).unwrap();
    watched(&mut json, &main, 2);
    settle::background(&mut json);
    let after = closed_codes(&mut json, &dir.join("b.jai")).unwrap();

    assert!(!is_noted(&after), "{after:?}");
}

#[test]
fn an_open_file_no_entry_reaches_is_noted() {
    let dir = project(
        "unreached-open",
        &[
            ("main.jai", MAIN),
            ("a.jai", A),
            ("b.jai", B),
            ("loose.jai", B),
        ],
    );
    let mut json = start(&dir);

    settle::background(&mut json);
    let loose = open_codes(&mut json, &dir.join("loose.jai"), B);

    assert_eq!(loose, vec![(3, "not-in-program".to_string())]);
    // Names it takes from elsewhere are not reported as unknown, as when it is closed.
    let uses = "uses_elsewhere :: () { x := helper(); print(\"%\\n\", x); }\n";
    let loose = open_codes(&mut json, &dir.join("scratch.jai"), uses);

    assert_eq!(loose, vec![(3, "not-in-program".to_string())]);
    let unloaded = open_codes(&mut json, &dir.join("b.jai"), B);

    assert!(is_noted(&unloaded), "b.jai is not loaded by main.jai");
    let reached = open_codes(&mut json, &dir.join("a.jai"), A);

    assert!(!is_noted(&reached), "{reached:?}");
}

/// What an entry imports from the project's modules or by path is part of its program, though
/// no `#load` names it.
#[test]
fn imported_files_are_part_of_the_program() {
    let main =
        "#import \"Basic\";\n#import \"Util\";\n#import,file \"extra.jai\";\nmain :: () {}\n";
    let dir = project(
        "unreached-imports",
        &[
            ("main.jai", main),
            ("modules/Util/module.jai", "#load \"part.jai\";\n"),
            ("modules/Util/part.jai", B),
            ("extra.jai", "extra :: () {}\n"),
            ("loose.jai", B),
        ],
    );
    let mut json = start(&dir);

    settle::background(&mut json);

    for reached in [
        "modules/Util/module.jai",
        "modules/Util/part.jai",
        "extra.jai",
    ] {
        let codes = closed_codes(&mut json, &dir.join(reached)).unwrap_or_default();

        assert!(!is_noted(&codes), "{reached}: {codes:?}");
    }

    let codes = closed_codes(&mut json, &dir.join("loose.jai")).unwrap();

    assert!(is_noted(&codes), "{codes:?}");
}

/// With no `jacket.toml`, a `main.jai` in a subfolder is an entry of its own and what it loads
/// is part of its program; only a file nothing loads is noted.
#[test]
fn subfolder_projects_without_a_config_are_programs() {
    let dir = project(
        "unreached-subfolders",
        &[
            ("gen/main.jai", "#load \"part.jai\";\nmain :: () {}\n"),
            ("gen/part.jai", "part :: () {}\n"),
            (
                "examples/basics/main.jai",
                "#load \"basics.jai\";\nmain :: () {}\n",
            ),
            ("examples/basics/basics.jai", "basics :: () {}\n"),
            ("examples/other/main.jai", "main :: () {}\n"),
            ("helper.jai", "helper :: () {}\n"),
        ],
    );
    let mut json = start(&dir);

    settle::background(&mut json);

    for file in [
        "gen/main.jai",
        "gen/part.jai",
        "examples/basics/main.jai",
        "examples/basics/basics.jai",
        "examples/other/main.jai",
    ] {
        let codes = closed_codes(&mut json, &dir.join(file)).unwrap_or_default();

        assert!(!is_noted(&codes), "{file}: {codes:?}");
    }

    let codes = closed_codes(&mut json, &dir.join("helper.jai")).expect("helper.jai");

    assert!(is_noted(&codes), "{codes:?}");
}

/// Without an entry there is no program to be left out of.
#[test]
fn a_workspace_without_entries_notes_nothing() {
    let dir = project("unreached-none", &[("a.jai", A), ("b.jai", B)]);
    let mut json = start(&dir);

    settle::background(&mut json);
    let opened = open_codes(&mut json, &dir.join("b.jai"), B);

    assert!(!is_noted(&opened), "{opened:?}");
}

/// A library project and one test file of it that imports the library by its folder's name, as
/// `jacket test` builds it.
fn library_with_test(name: &str, jacket_toml: &str) -> (test_support::TempDir, String) {
    let dir = project(
        name,
        &[
            ("jacket.toml", jacket_toml),
            (
                "module.jai",
                "slugify :: (s: string) -> string { return s; }\n",
            ),
            ("tests/support/helper.jai", "// loaded by nothing\n"),
        ],
    );
    let module = dir.file_name().unwrap().to_string_lossy().into_owned();
    let test = format!(
        "#import \"Extensions/Testing\";\n#import \"{module}\";\n\n\
         @test\nslugify_keeps_words :: () {{\n    expect_equal(slugify(\"a\"), \"a\");\n}}\n"
    );

    (dir, test)
}

/// A test file is a program of its own: `jacket test` builds it with the project's folder
/// importable by name, so it is not left out of every program and its import resolves.
#[test]
fn a_test_file_is_an_entry_whether_open_or_closed() {
    let (dir, test) = library_with_test("test-entry", "[project]\nentry = [\"module.jai\"]\n");

    std::fs::write(dir.join("tests/slugify.jai"), &test).unwrap();
    let mut json = start(&dir);

    settle::background(&mut json);
    let closed = closed_codes(&mut json, &dir.join("tests/slugify.jai")).unwrap_or_default();

    assert!(!is_noted(&closed), "{closed:?}");
    let open = open_codes(&mut json, &dir.join("tests/slugify.jai"), &test);

    assert_eq!(open, Vec::<(u64, String)>::new());
    // Only the files a test program names are part of one: a helper nothing loads is not.
    let helper = closed_codes(&mut json, &dir.join("tests/support/helper.jai")).unwrap_or_default();

    assert!(is_noted(&helper), "{helper:?}");
}

/// `[test] paths` names the folders whose `tests/` hold test files.
#[test]
fn test_files_follow_the_configured_test_paths() {
    let (dir, test) = library_with_test(
        "test-entry-paths",
        "[project]\nentry = [\"module.jai\"]\n\n[test]\npaths = [\"sub\"]\n",
    );

    std::fs::create_dir_all(dir.join("sub/tests")).unwrap();
    std::fs::write(dir.join("sub/module.jai"), "inner :: () {}\n").unwrap();
    std::fs::write(dir.join("sub/tests/a.jai"), &test).unwrap();
    std::fs::write(dir.join("tests/b.jai"), &test).unwrap();
    let mut json = start(&dir);

    settle::background(&mut json);
    let listed = open_codes(&mut json, &dir.join("sub/tests/a.jai"), &test);

    assert!(!is_noted(&listed), "{listed:?}");
    // `tests/` of the project folder is not a configured root, so its files stay in no program.
    let unlisted = open_codes(&mut json, &dir.join("tests/b.jai"), &test);

    assert!(is_noted(&unlisted), "{unlisted:?}");
}

/// The lints of a program's closed files are made from the compile its check just used, so
/// what indexing ends with already has them, and the work after it changes nothing.
#[test]
fn closed_file_lints_come_with_the_check() {
    let dir = project(
        "indexed-lints-after",
        &[
            (
                "main.jai",
                "#import \"Basic\";\n#load \"ready.jai\";\nmain :: () { check(); }\n",
            ),
            (
                "ready.jai",
                "is_ready :: () -> bool { return true; }\n\
                 check :: () { ready := is_ready(); if ready == true print(\"ready\\n\"); }\n",
            ),
        ],
    );
    let file = dir.join("ready.jai");
    let mut json = start(&dir);

    for _ in 0..100 {
        if !json.indexing_pending() {
            break;
        }

        json.background_work().unwrap();
    }

    assert!(!json.indexing_pending(), "indexing did not finish");
    let indexed = closed_codes(&mut json, &file).expect("ready.jai is part of the program");

    assert!(
        indexed.iter().any(|(_, code)| code == "bool_comparison"),
        "{indexed:?}"
    );
    settle::background(&mut json);
    let settled = closed_codes(&mut json, &file).unwrap();

    assert_eq!(indexed, settled);
}
