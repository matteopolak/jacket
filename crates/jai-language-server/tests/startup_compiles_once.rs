//! A restart does each program's work once: with a file open, indexing a workspace of build
//! metaprograms and tests compiles every program one time, on a cold start and on a restart that
//! finds the index store filled.
//!
//! Its own test binary: compiles are counted per server.
use jai_language_server::{JsonSession, Limits};
use serde_json::{Value, json};
use test_support::lsp::{environment, project, uri_of};
use test_support::tmp::TempDir;

const BUILDS: usize = 3;
const TESTS: usize = 2;

/// A build metaprogram that makes a workspace of the folder's `main.jai`.
const BUILD: &str = "#import \"Basic\";\n#import \"Compiler\";\n#run build();\n\
build :: () {\n    w := compiler_create_workspace(\"app\");\n    options := get_build_options(w);\n    \
options.output_type = .NO_OUTPUT;\n    set_build_options(options, w);\n    compiler_begin_intercept(w);\n    \
add_build_file(tprint(\"%main.jai\", #filepath), w);\n    while true {\n        message := compiler_wait_for_message();\n        \
if message.kind == .COMPLETE break;\n    }\n    compiler_end_intercept(w);\n}\n";

fn files() -> Vec<(String, String)> {
    let entries: Vec<String> = (0..BUILDS)
        .map(|n| format!("\"app_{n}/build.jai\""))
        .collect();
    let mut files = vec![(
        "jacket.toml".to_string(),
        format!("[project]\nentry = [{}]\n", entries.join(", ")),
    )];

    for n in 0..BUILDS {
        files.push((format!("app_{n}/build.jai"), BUILD.into()));
        files.push((
            format!("app_{n}/main.jai"),
            format!("main :: () {{ x := {n}; }}\n"),
        ));
    }

    for n in 0..TESTS {
        files.push((format!("tests/t{n}.jai"), "main :: () { y := 1; }\n".into()));
    }

    files
}

fn send(json: &mut JsonSession, message: &Value) {
    json.handle_json(&message.to_string()).unwrap();
}

/// Starts a server on `dir` with `open` open, runs the transport's idle loop until indexing ends
/// and returns the roots of the compiles it started, in order.
fn compiled_by_indexing(dir: &std::path::Path, store: &TempDir, open: &str) -> Vec<String> {
    let mut json = JsonSession::new(Limits::default(), environment());

    json.set_index_store(Some(store.path().to_path_buf()));
    json.record_compile_log(true);
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "capabilities": {},
            "initializationOptions": {"indexing": "all"},
            "workspaceFolders": [{"uri": uri_of(dir).as_str(), "name": "w"}]}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );
    let path = dir.join(open);

    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {
            "uri": uri_of(&path).as_str(), "languageId": "jai", "version": 1,
            "text": std::fs::read_to_string(&path).unwrap()}}}),
    );

    for _ in 0..2000 {
        if json.indexing_finished() && !json.has_background_work() {
            break;
        }

        if json.has_background_work() {
            json.background_work().unwrap();
        }
    }

    assert!(json.indexing_finished(), "indexing never ended");

    json.session()
        .compile_log()
        .iter()
        .map(|record| {
            record
                .root
                .strip_prefix(dir)
                .unwrap_or(&record.root)
                .display()
                .to_string()
        })
        .collect()
}

#[test]
fn indexing_compiles_each_program_once_on_every_start() {
    let owned = files();
    let borrowed: Vec<(&str, &str)> = owned
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    let dir = project("startup-once", &borrowed);
    let store = TempDir::new("jailsp-startup-store");

    for start in ["cold start", "restart"] {
        let mut compiled = compiled_by_indexing(dir.path(), &store, "app_0/main.jai");

        compiled.sort();
        let mut once = compiled.clone();

        once.dedup();
        assert_eq!(compiled, once, "{start}: a program was compiled twice");
        assert_eq!(compiled.len(), BUILDS + TESTS, "{start}: {compiled:?}");
    }
}
