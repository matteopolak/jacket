//! What a compile nobody waits for allocates is its own memory: all of it goes back when the
//! compile is retired. An allocation-count test: the blocks the regions hold are counted, so a
//! block copied out of a compile that outlives it shows up as a block that is not freed. A
//! compile an open document waits for is not made in a region.
//!
//! A test binary of its own: it installs the region allocator and counts the whole process.
// Regions are Unix-only (`region.rs`).
#![cfg(unix)]
use std::alloc::System;

use jai_language_server::region::{RegionAlloc, stats};
use jai_language_server::{JsonSession, Limits};
use serde_json::{Value, json};
use test_support::lsp::{environment, project, session, uri_of};

#[global_allocator]
static ALLOCATOR: RegionAlloc<System> = RegionAlloc(System);

/// A program with `n` procedures, each with a few locals.
fn program(n: usize) -> String {
    let mut text = String::from("main :: () {\n    x := 0;\n");

    for i in 0..n {
        text.push_str(&format!("    x += p{i}({i});\n"));
    }

    text.push_str("}\n");

    for i in 0..n {
        text.push_str(&format!(
            "p{i} :: (a: int) -> int {{ b := a + {i}; c := b * 2; return c - a; }}\n"
        ));
    }

    // A missing operator makes the compile look up the standard library's index, which later
    // compiles share.
    text.push_str("S :: struct { x: int; }\nbad :: () { s: S; t := s + 1; }\n");

    text
}

fn send(json: &mut JsonSession, message: &Value) {
    json.handle_json(&message.to_string()).unwrap();
}

#[test]
fn indexing_compiles_leave_no_block_behind_and_an_open_document_makes_none() {
    let big = program(400);
    let dir = project("region-freed", &[("main.jai", big.as_str())]);
    let path = dir.join("main.jai");

    // A compile an open document waits for is made among the system allocator's blocks.
    let mut s = session();
    let uri = uri_of(&path);

    s.open(uri.clone(), 1, big.clone()).unwrap();
    let _ = s.diagnostics(&uri).unwrap();

    s.background_work();

    let urgent = stats();

    assert_eq!(
        urgent.allocations, 0,
        "an open document's compile is not a region's: {urgent:?}"
    );
    drop(s);

    // Indexing compiles each program with nobody waiting: the compile is a region's, and once
    // indexing is over nothing of it is left.
    let mut json = JsonSession::new(Limits::default(), environment());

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
