//! Indexing as a client sees it: the workspace report follows an unsaved change, and starting up
//! compiles each program once. What an edit or a save compiles again is in
//! `internals/reindex_scope.rs`.
use std::sync::Arc;

use test_support::lsp::server::{Server, Setup};
use test_support::lsp::{settle, uri_of};
use test_support::tmp::TempDir;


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
fn reported_errors(server: &mut Server, uri: &str) -> usize {
    server.background();
    server
        .workspace_reports()
        .into_iter()
        .filter(|(other, _)| other == uri)
        .flat_map(|(_, found)| found)
        .filter(|d| d.severity == 1)
        .count()
}

#[test]
fn the_workspace_report_of_a_file_follows_an_unsaved_change_to_what_it_loads() {
    const LIB: &str = "value :: () -> int {\n    return 1;\n}\n";
    const LIB_STRING: &str = "value :: () -> string {\n    return \"a\";\n}\n";
    const MAIN: &str = "#load \"lib.jai\";\n\nmain :: () {\n    n: int = value();\n}\n";
    let mut server = Setup::stdlib()
        .capabilities(serde_json::json!({"textDocument": {"diagnostic": {}}}))
        .project(&[
            ("jacket.toml", "[project]\nentry = [\"main.jai\"]\n"),
            ("lib.jai", LIB),
            ("main.jai", MAIN),
        ])
        .start();

    // Only the open files' programs are checked.
    server.set_indexing("open");

    let mut lib = server.open("lib.jai", LIB);
    let main = server.open("main.jai", MAIN);

    assert_eq!(reported_errors(&mut server, main.uri()), 0);
    server.replace(&mut lib, LIB_STRING);
    assert_eq!(
        reported_errors(&mut server, main.uri()),
        1,
        "the type error"
    );
    server.replace(&mut lib, LIB);
    assert_eq!(
        reported_errors(&mut server, main.uri()),
        0,
        "and not any more"
    );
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

    let mut json = jai_language_server::JsonSession::new(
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

    settle::background(&mut json);

    assert_eq!(json.compile_counts().0, COUNT);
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

    let mut json = jai_language_server::JsonSession::new(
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

    settle::on_workers(&mut json, &landed, |_| {});

    assert_eq!(json.compile_counts().0, COUNT);
}
