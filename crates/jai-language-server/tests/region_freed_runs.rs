//! What compile-time code makes while a compile is checked is the compile's own memory too: the
//! interpreter's heap bookkeeping, the stored results of a run that started a program, the
//! files a build metaprogram added and the locks each of those first takes. After indexing a
//! program that does all of that, no region block is left.
//!
//! A test binary of its own: it installs the region allocator and counts the whole process.
// Regions are Unix-only (`region.rs`).
#![cfg(unix)]
use std::alloc::System;

use jai_language_server::region::{RegionAlloc, stats};
use jai_language_server::{JsonSession, Limits};
use serde_json::{Value, json};
use test_support::lsp::{environment, project, uri_of};

#[global_allocator]
static ALLOCATOR: RegionAlloc<System> = RegionAlloc(System);

const BUILD: &str = "#import \"Basic\";\n#import \"Compiler\";\n#run build();\n\
build :: () {\n    w := compiler_create_workspace(\"app\");\n    options := get_build_options(w);\n    \
options.output_type = .NO_OUTPUT;\n    set_build_options(options, w);\n    compiler_begin_intercept(w);\n    \
add_build_file(tprint(\"%main.jai\", #filepath), w);\n    while true {\n        message := compiler_wait_for_message();\n        \
if message.kind == .COMPLETE break;\n    }\n    compiler_end_intercept(w);\n}\n";

/// A program whose compile-time code allocates and frees on the interpreter's heap and starts a
/// program, and whose arithmetic on a struct is missing an operator (which looks the library's
/// index up).
const MAIN: &str = "#import \"Basic\";\n#import \"Process\";\n#import \"String\";\n\
ANSWER :: #run -> string {\n    p := alloc(64);\n    q := alloc(32);\n    free(p);\n    free(q);\n    \
result, output := run_command(\"/bin/sh\", \"-c\", \"echo hi\", capture_and_return_output = true);\n    \
if result.type == .EXITED return trim(output);\n    return \"failed\";\n}\n\
S :: struct { x: int; }\nbad :: () { s: S; t := s + 1; }\nmain :: () {}\n";

fn send(json: &mut JsonSession, message: &Value) {
    json.handle_json(&message.to_string()).unwrap();
}

#[test]
fn indexing_a_program_with_runs_and_a_build_leaves_no_block_behind() {
    let dir = project(
        "region-freed-runs",
        &[
            ("jacket.toml", "[project]\nentry = [\"build.jai\"]\n"),
            ("build.jai", BUILD),
            ("main.jai", MAIN),
        ],
    );
    let mut json = JsonSession::new(Limits::default(), environment());

    json.set_trusted(true);
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "capabilities": {},
            "initializationOptions": {"indexing": "all"},
            "workspaceFolders": [{"uri": uri_of(&dir).as_str(), "name": "w"}]}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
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
    let indexed = stats();

    assert!(
        indexed.allocations > 1_000,
        "indexing compiles in a region: {indexed:?}"
    );
    assert_eq!(
        (indexed.regions, indexed.blocks, indexed.chunk_bytes),
        (0, 0, 0),
        "a retired compile leaves nothing held: {indexed:?}"
    );
}
