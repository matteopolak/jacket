//! What an edit or a save invalidates: saving a stdlib file the editor has open, or rewriting one
//! with its text, compiles nothing again; an edit in one program leaves the others checked.
use std::path::Path;
use std::sync::Arc;

use jai_language_server::{DocumentUri, Session, TextChange};
use test_support::lsp::{session_over, uri_of};
use test_support::tmp::TempDir;

const MODULE: &str = "shared :: () -> int { return 1; }\n";
const PROGRAMS: [&str; 4] = ["a/main.jai", "b/main.jai", "c/main.jai", "d/main.jai"];

fn program(name: &str) -> String {
    format!("#import \"Shared\";\nmain :: () {{ x := shared(); }}\n// {name}\n")
}

/// Four programs importing the stdlib module `Shared`: `(project, stdlib, session)`.
fn workspace(name: &str) -> (TempDir, TempDir, Session) {
    let project = TempDir::new(&format!("jailsp-{name}-project"));
    let stdlib = TempDir::new(&format!("jailsp-{name}-stdlib"));

    for file in PROGRAMS {
        project.write_all(&[(file, &program(file))]);
    }

    stdlib.write_all(&[("Shared/module.jai", MODULE)]);
    let mut s = session_over(
        Arc::new(jaic::sema::NativeFs),
        &[stdlib.path().to_str().unwrap()],
        None,
    );

    s.set_workspace_folders(vec![project.path().to_path_buf()]);
    (project, stdlib, s)
}

/// Runs the idle indexing to the end.
fn index(s: &Session) {
    for _ in 0..200 {
        if !s.indexing_pending() {
            return;
        }

        s.index_workspace();
    }

    panic!("indexing does not finish");
}

fn replace(s: &mut Session, uri: &DocumentUri, version: i32, text: &str) {
    s.change(
        uri,
        version,
        &[TextChange {
            range: None,
            range_length: None,
            text: text.into(),
        }],
    )
    .unwrap();
}

fn saved(s: &mut Session, path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
    s.saved_file_changed(path, false);
}

#[test]
fn saving_an_open_stdlib_file_compiles_nothing_again() {
    let (project, stdlib, mut s) = workspace("stdlib-save-open");
    let module = stdlib.path().join("Shared/module.jai");
    let (a, shared) = (uri_of(&project.path().join("a/main.jai")), uri_of(&module));

    s.open(a.clone(), 1, program("a.jai")).unwrap();
    s.open(shared.clone(), 1, MODULE.into()).unwrap();
    index(&s);
    let edited = "shared :: () -> int { return 2; }\n";

    replace(&mut s, &shared, 2, edited);
    index(&s);
    let (compiles, _) = s.compile_counts();

    saved(&mut s, &module, edited);
    index(&s);
    assert_eq!(s.compile_counts().0, compiles, "the buffer was compiled");
    assert!(s.diagnostics(&a).is_ok());
}

#[test]
fn rewriting_a_closed_stdlib_file_with_its_text_compiles_nothing_again() {
    let (project, stdlib, mut s) = workspace("stdlib-save-same");
    let module = stdlib.path().join("Shared/module.jai");

    s.open(
        uri_of(&project.path().join("a/main.jai")),
        1,
        program("a.jai"),
    )
    .unwrap();
    index(&s);
    let (compiles, _) = s.compile_counts();

    saved(&mut s, &module, MODULE);
    index(&s);
    assert_eq!(s.compile_counts().0, compiles);
}

#[test]
fn an_edit_in_one_program_compiles_only_that_program_again() {
    let (project, _stdlib, mut s) = workspace("edit-one-program");
    let a = uri_of(&project.path().join("a/main.jai"));

    s.open(a.clone(), 1, program("a.jai")).unwrap();
    index(&s);
    let (compiles, _) = s.compile_counts();

    replace(
        &mut s,
        &a,
        2,
        "#import \"Shared\";\nmain :: () { x : int = \"\"; }\n",
    );
    index(&s);
    assert!(s.diagnostics(&a).is_ok());
    assert_eq!(s.compile_counts().0, compiles + 1, "only a.jai's program");
}

#[test]
fn rewriting_a_closed_stdlib_file_with_new_text_compiles_its_programs_again() {
    let (project, stdlib, mut s) = workspace("stdlib-save-new");
    let module = stdlib.path().join("Shared/module.jai");

    s.open(
        uri_of(&project.path().join("a/main.jai")),
        1,
        program("a.jai"),
    )
    .unwrap();
    index(&s);
    let (compiles, _) = s.compile_counts();

    saved(&mut s, &module, "shared :: () -> int { return 3; }\n");
    index(&s);
    assert!(s.compile_counts().0 > compiles);
}

#[test]
fn indexing_after_an_edit_skips_the_programs_it_did_not_touch() {
    let (project, _stdlib, mut s) = workspace("edit-skips");
    let last = uri_of(&project.path().join("d/main.jai"));

    s.open(last.clone(), 1, program("d.jai")).unwrap();
    index(&s);
    assert_eq!(s.indexing_counts().1, 4, "four programs");
    // A change outside any body, so that the program's graph is stale.
    replace(
        &mut s,
        &last,
        2,
        "#import \"Shared\";\nT :: struct { n: int; }\nmain :: () {}\n",
    );
    let mut steps = 0;

    for _ in 0..50 {
        if !s.indexing_pending() {
            break;
        }

        s.index_workspace();

        steps += 1;
    }

    assert!(steps <= 2, "{steps} steps for one stale program of four");
}

#[test]
fn a_changed_stdlib_module_compiles_only_the_programs_that_import_it() {
    let (project, stdlib, mut s) = workspace("stdlib-importers");
    let module = stdlib.path().join("Shared/module.jai");

    for name in ["e", "f"] {
        project.write_all(&[(&format!("{name}/main.jai"), "main :: () { x := 1; }\n")]);
    }

    s.set_workspace_folders(vec![project.path().to_path_buf()]);
    index(&s);
    assert_eq!(s.indexing_counts().1, 6, "six programs");
    let (compiles, _) = s.compile_counts();

    saved(&mut s, &module, "shared :: () -> int { return 5; }\n");
    index(&s);
    assert_eq!(
        s.compile_counts().0,
        compiles + 4,
        "the four programs that import Shared"
    );
}

#[test]
fn programs_with_an_open_document_are_indexed_first() {
    let (project, _stdlib, mut s) = workspace("open-first");
    let last = project.path().join("d/main.jai");

    s.open(uri_of(&last), 1, program("d/main.jai")).unwrap();
    s.index_workspace();
    s.index_workspace();
    // Whatever the first step compiled, the open program is one of the first two.
    let (compiles, _) = s.compile_counts();

    assert!(s.diagnostics(&uri_of(&last)).is_ok());
    assert_eq!(
        s.compile_counts().0,
        compiles,
        "its compile is already there"
    );
}

#[test]
fn a_program_with_errors_is_not_checked_again_by_an_edit_elsewhere() {
    let (project, _stdlib, mut s) = workspace("failing-stays");

    project.write_all(&[("g/main.jai", "main :: () { missing_name(); }\n")]);
    s.set_workspace_folders(vec![project.path().to_path_buf()]);
    let d = uri_of(&project.path().join("d/main.jai"));

    s.open(d.clone(), 1, program("d/main.jai")).unwrap();
    index(&s);
    assert_eq!(s.indexing_counts().1, 5, "five programs");
    let (compiles, _) = s.compile_counts();

    replace(
        &mut s,
        &d,
        2,
        "#import \"Shared\";\nT :: struct { n: int; }\nmain :: () {}\n",
    );
    let mut steps = 0;

    for _ in 0..50 {
        if !s.indexing_pending() {
            break;
        }

        s.index_workspace();
        steps += 1;
    }

    assert!(steps <= 2, "{steps} steps for one stale program of five");
    assert!(s.compile_counts().0 <= compiles + 1, "only d's program");
}

fn say(
    json: &mut jai_language_server::JsonSession,
    message: &serde_json::Value,
) -> Vec<serde_json::Value> {
    json.handle_json(&message.to_string())
        .unwrap()
        .iter()
        .map(|m| serde_json::from_str(m).unwrap())
        .collect()
}

/// The errors `workspace/diagnostic` reports for `uri`, after the background work is done.
fn reported_errors(json: &mut jai_language_server::JsonSession, id: u64, uri: &str) -> usize {
    for _ in 0..200 {
        if !json.has_background_work() {
            break;
        }

        json.background_work().unwrap();
    }

    let answers = say(
        json,
        &serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "workspace/diagnostic",
            "params": {"identifier": "jai", "previousResultIds": []}}),
    );
    let report = answers.iter().find(|m| m["id"] == id).expect("an answer");

    report["result"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["uri"] == uri)
        .flat_map(|item| item["items"].as_array().cloned().unwrap_or_default())
        .filter(|d| d["severity"] == 1)
        .count()
}

#[test]
fn the_workspace_report_of_a_file_follows_an_unsaved_change_to_what_it_loads() {
    const LIB: &str = "value :: () -> int {\n    return 1;\n}\n";
    const LIB_STRING: &str = "value :: () -> string {\n    return \"a\";\n}\n";
    const MAIN: &str = "#load \"lib.jai\";\n\nmain :: () {\n    n: int = value();\n}\n";
    let project = TempDir::new("jailsp-report-follows");

    project.write_all(&[
        ("jacket.toml", "[project]\nentry = [\"main.jai\"]\n"),
        ("lib.jai", LIB),
        ("main.jai", MAIN),
    ]);
    let (root, lib, main) = (
        uri_of(project.path()),
        uri_of(&project.path().join("lib.jai")),
        uri_of(&project.path().join("main.jai")),
    );
    let mut json = jai_language_server::JsonSession::with_environment(
        jai_language_server::Limits::default(),
        test_support::lsp::environment(),
    );

    say(
        &mut json,
        &serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "workspaceFolders": [{"uri": root.as_str(), "name": "w"}],
            "capabilities": {"textDocument": {"diagnostic": {}}}}}),
    );
    say(
        &mut json,
        &serde_json::json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );
    // Only the open files' programs are checked.
    say(
        &mut json,
        &serde_json::json!({"jsonrpc": "2.0", "method": "jai/setIndexing", "params": {"indexing": "open"}}),
    );

    for (uri, text) in [(&lib, LIB), (&main, MAIN)] {
        say(
            &mut json,
            &serde_json::json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
                "textDocument": {"uri": uri.as_str(), "languageId": "jai", "version": 1, "text": text}}}),
        );
    }

    let change = |json: &mut jai_language_server::JsonSession, version: u32, text: &str| {
        say(
            json,
            &serde_json::json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
                "textDocument": {"uri": lib.as_str(), "version": version},
                "contentChanges": [{"text": text}]}}),
        );
    };

    assert_eq!(reported_errors(&mut json, 10, main.as_str()), 0);
    change(&mut json, 2, LIB_STRING);
    assert_eq!(
        reported_errors(&mut json, 11, main.as_str()),
        1,
        "the type error"
    );
    change(&mut json, 3, LIB);
    assert_eq!(
        reported_errors(&mut json, 12, main.as_str()),
        0,
        "and not any more"
    );
}

#[test]
fn deleting_or_creating_a_file_no_program_asked_about_compiles_nothing_again() {
    let (project, _stdlib, mut s) = workspace("topology");
    let a = uri_of(&project.path().join("a/main.jai"));

    project.write_all(&[("notes/readme.txt", "x")]);
    s.open(a, 1, program("a/main.jai")).unwrap();
    index(&s);
    let (compiles, _) = s.compile_counts();
    let extra = project.path().join("notes/other.txt");

    std::fs::write(&extra, "y").unwrap();
    s.file_changed(&extra, true);
    std::fs::remove_file(&extra).unwrap();
    s.file_changed(&extra, true);
    index(&s);
    assert_eq!(s.compile_counts().0, compiles);
}

#[test]
fn a_comment_in_jacket_toml_compiles_nothing_again() {
    let project = TempDir::new("jailsp-toml-comment");
    let stdlib = TempDir::new("jailsp-toml-comment-stdlib");

    stdlib.write_all(&[("Shared/module.jai", MODULE)]);
    project.write_all(&[
        ("jacket.toml", "[project]\nentry = [\"main.jai\"]\n"),
        ("main.jai", &program("main.jai")),
    ]);
    let mut s = session_over(
        Arc::new(jaic::sema::NativeFs),
        &[stdlib.path().to_str().unwrap()],
        None,
    );

    s.set_workspace_folders(vec![project.path().to_path_buf()]);
    s.open(
        uri_of(&project.path().join("main.jai")),
        1,
        program("main.jai"),
    )
    .unwrap();
    index(&s);
    let (compiles, _) = s.compile_counts();
    let toml = project.path().join("jacket.toml");

    saved(
        &mut s,
        &toml,
        "# the entry\n[project]\nentry = [\"main.jai\"]\n",
    );
    index(&s);
    assert_eq!(s.compile_counts().0, compiles);
}

#[test]
fn starting_up_compiles_each_program_once_for_its_check_and_its_lints() {
    const COUNT: usize = 12;
    let project = TempDir::new("jailsp-startup-once");

    for n in 0..COUNT {
        project.write_all(&[(
            &format!("p{n}/main.jai"),
            &format!("main :: () {{ x: int = {n}; }}\n"),
        )]);
    }

    let mut json = jai_language_server::JsonSession::with_environment(
        jai_language_server::Limits::default(),
        test_support::lsp::environment(),
    );

    say(
        &mut json,
        &serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "workspaceFolders": [{"uri": uri_of(project.path()).as_str(), "name": "w"}],
            "capabilities": {"textDocument": {"diagnostic": {}}}}}),
    );
    say(
        &mut json,
        &serde_json::json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );

    for _ in 0..2000 {
        if !json.has_background_work() {
            break;
        }

        json.background_work().unwrap();
    }

    assert!(!json.has_background_work(), "background work never ended");
    assert_eq!(json.compile_counts().0, COUNT);
}

#[test]
fn a_program_that_stopped_compiling_is_not_checked_again_by_an_edit_elsewhere() {
    let (project, stdlib, mut s) = workspace("stopped-stays");
    let d = uri_of(&project.path().join("d/main.jai"));

    s.open(d.clone(), 1, program("d/main.jai")).unwrap();
    index(&s);
    saved(
        &mut s,
        &stdlib.path().join("Shared/module.jai"),
        "shared :: () -> int { return \"a\"; }\n",
    );
    index(&s);
    let (compiles, _) = s.compile_counts();

    replace(
        &mut s,
        &d,
        2,
        "#import \"Shared\";\nT :: struct { n: int; }\nmain :: () {}\n",
    );
    let mut steps = 0;

    for _ in 0..50 {
        if !s.indexing_pending() {
            break;
        }

        s.index_workspace();
        steps += 1;
    }

    assert!(steps <= 2, "{steps} steps for one edited program of four");
    assert!(s.compile_counts().0 <= compiles + 1, "only d's program");
}

#[test]
fn saving_a_stdlib_file_a_program_does_not_import_compiles_nothing_again_even_with_errors() {
    let (project, stdlib, mut s) = workspace("stdlib-unrelated");

    stdlib.write_all(&[("Other/module.jai", "other :: () -> int { return 1; }\n")]);
    project.write_all(&[(
        "e/main.jai",
        "#import \"Shared\";\nmain :: () { shared_typo(); }\n",
    )]);
    s.set_workspace_folders(vec![project.path().to_path_buf()]);
    index(&s);
    let (compiles, _) = s.compile_counts();

    saved(
        &mut s,
        &stdlib.path().join("Other/module.jai"),
        "other :: () -> int { return 2; }\n",
    );
    index(&s);
    assert_eq!(s.compile_counts().0, compiles);
}

#[test]
fn starting_up_on_workers_compiles_each_program_once() {
    const COUNT: usize = 12;
    let project = TempDir::new("jailsp-startup-workers");

    for n in 0..COUNT {
        project.write_all(&[(
            &format!("p{n}/main.jai"),
            &format!("main :: () {{ x: int = {n}; }}\n"),
        )]);
    }

    let mut json = jai_language_server::JsonSession::with_environment(
        jai_language_server::Limits::default(),
        test_support::lsp::environment(),
    );
    let (wake, landed) = std::sync::mpsc::channel::<()>();

    json.compile_on_workers(Arc::new(move || {
        let _ = wake.send(());
    }));
    say(
        &mut json,
        &serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "workspaceFolders": [{"uri": uri_of(project.path()).as_str(), "name": "w"}],
            "capabilities": {"textDocument": {"diagnostic": {}}}}}),
    );
    say(
        &mut json,
        &serde_json::json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );

    let mut quiet = 0;

    for _ in 0..4000 {
        let _ = landed.recv_timeout(std::time::Duration::from_millis(20));

        json.compiles_landed().unwrap();
        json.background_work().unwrap();

        quiet = if json.has_background_work() || json.compile_counts().0 == 0 {
            0
        } else {
            quiet + 1
        };

        if quiet > 25 {
            break;
        }
    }

    assert!(!json.has_background_work(), "background work never ended");
    assert_eq!(json.compile_counts().0, COUNT);
}
