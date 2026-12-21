//! What a compile allocates is its own memory: it is held while the compile is kept, and all of
//! it goes back when the compile is retired. An allocation-count test: the blocks the regions
//! hold are counted, so a block copied out of a compile that outlives it shows up as a block
//! that is not freed.
//!
//! A test binary of its own: it installs the region allocator and counts the whole process.
use std::alloc::System;

use jai_language_server::region::{RegionAlloc, stats};
use test_support::lsp::{project, session, uri_of};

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

    text
}

#[test]
fn a_retired_compile_gives_back_every_block_it_made() {
    let big = program(400);
    let small = program(2);
    let dir = project(
        "region-freed",
        &[("big.jai", big.as_str()), ("small.jai", small.as_str())],
    );
    let before = stats();
    let mut s = session();

    assert_eq!(before.blocks, 0, "nothing is held before a compile");
    let compile = |s: &mut jai_language_server::Session, name: &str, text: &str| {
        let uri = uri_of(&dir.join(name));

        s.open(uri.clone(), 1, text.to_string()).unwrap();
        let _ = s.diagnostics(&uri).unwrap();

        // The compile a check replaced is freed when the server is idle.
        s.background_work();

        (uri, stats())
    };
    let (small_uri, first) = compile(&mut s, "small.jai", &small);

    assert_eq!(first.regions, 1, "the compile has one region: {first:?}");
    assert!(
        first.blocks > 1_000,
        "a compile makes many blocks: {first:?}"
    );

    // The small compile is retired and the next one frees it.
    s.unload_program(&dir.join("small.jai"));
    s.close(&small_uri).unwrap();
    let (big_uri, held) = compile(&mut s, "big.jai", &big);

    assert_eq!(
        held.regions, 1,
        "the retired compile's region is gone: {held:?}"
    );
    assert!(
        held.blocks > first.blocks * 2,
        "a larger program holds more: {first:?} then {held:?}"
    );

    s.unload_program(&dir.join("big.jai"));
    s.close(&big_uri).unwrap();
    let (_, after) = compile(&mut s, "small.jai", &small);

    assert_eq!(
        after.regions, 1,
        "only the new compile's region is left: {after:?}"
    );
    assert!(
        after.blocks * 2 < held.blocks,
        "the retired compile's blocks are freed: {first:?} then {held:?} then {after:?}"
    );
    assert!(
        after.chunk_bytes < held.chunk_bytes,
        "{held:?} then {after:?}"
    );

    drop(s);
    let end = stats();

    assert_eq!(
        (end.regions, end.blocks, end.chunk_bytes),
        (0, 0, 0),
        "dropping the session leaves nothing held: {end:?}"
    );
}
