#![cfg(not(target_arch = "wasm32"))]
//! The real server over stdio indexing a workspace of many programs: the loop sleeps as a
//! worker makes the lints of one program, instead of trying the next again and again, and the
//! next program is compiled at the same time.
use serde_json::json;
use test_support::lsp::stdio::Server;
use test_support::lsp::uri_of;

const PROGRAMS: usize = 16;

/// The statistics of a server that indexed `PROGRAMS` programs.
fn indexed() -> serde_json::Value {
    let dir = test_support::TempDir::new("jailsp-stdio-indexing");

    for n in 0..PROGRAMS {
        let program = dir.path().join(format!("p{n}"));

        std::fs::create_dir_all(&program).unwrap();
        std::fs::write(
            program.join("main.jai"),
            format!("#import \"Basic\";\n\nmain :: () {{\n    print(\"%\\n\", {n});\n}}\n"),
        )
        .unwrap();
    }

    let root = uri_of(dir.path());
    let server = Server::start(env!("CARGO_BIN_EXE_jailsp"));

    server.initialize(json!({
        "workspaceFolders": [{"uri": root.as_str(), "name": "w"}],
        "initializationOptions": {"indexing": "all"},
        "capabilities": {"window": {"workDoneProgress": true}}}));
    server.wait_for("the end of indexing", |m| {
        m["method"] == "$/progress" && m["params"]["value"]["kind"] == "end"
    });
    server.request("jai/stats", serde_json::Value::Null)
}

#[test]
fn indexing_waits_for_the_workers_rather_than_asking_them_again_and_again() {
    let stats = indexed();
    let steps = stats["steps"]["background work"]["count"]
        .as_u64()
        .expect("background work was timed");

    // A step for each program, and a few for what else is left; trying again at once as a
    // worker holds the compile, as the loop did, took thousands.
    assert!(
        steps < 20 * PROGRAMS as u64,
        "{steps} steps of background work"
    );
}

#[test]
fn the_next_program_is_compiled_as_the_lints_of_the_one_before_are_made() {
    let stats = indexed();
    let beside = stats["compilesBesideLints"].as_u64().expect("counted");

    assert!(
        beside >= PROGRAMS as u64 / 2,
        "{beside} of {PROGRAMS} compiles"
    );
}
