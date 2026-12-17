//! Looking a run up in the store costs no more memory than the run needs, however much code it has.
//!
//! Its own test binary: the counting allocator is the global one.
//!
//! Ours: the unit store's keys for compile-time runs
use std::alloc::System;
use std::path::PathBuf;
use std::sync::Arc;

use jaic::memory_limit::{CountingAllocator, count_allocations, tally};
use jaic::sema::unit_cache::UnitCache;
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};

#[global_allocator]
static ALLOCATOR: CountingAllocator<System> = CountingAllocator(System);

/// The bytes allocated by compiling `program`, with the store or without.
fn allocated(program: &str, store: bool) -> u64 {
    let dir = test_support::TempDir::new("unit-run-key");
    let entry: PathBuf = dir.join("program.jai");
    let stdlib = test_support::repo::root().join("stdlib");
    let mut options = Options::host();

    std::fs::write(&entry, program).unwrap();
    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    options.unit_cache = store.then(|| Arc::new(UnitCache::default()));

    let mut compiler = Compiler::new(options, Arc::new(NativeFs));

    count_allocations(true);

    let before = tally();

    compiler
        .begin_sources(&[ProgramSource::File(entry)])
        .and_then(|()| compiler.finish_program())
        .expect("the program compiles");

    let spent = tally().since(before).bytes;

    count_allocations(false);
    std::mem::forget(compiler);
    spent
}

/// One test: the count is process-wide.
#[test]
fn the_key_of_a_run_of_generated_code_is_not_made_of_its_text() {
    let steps = "    x += 1;\n".repeat(30_000);
    let program = format!("#import \"Basic\";\n#run {{\n    x := 0;\n{steps}}}\nmain :: () {{}}\n");
    let listing = 30_000 * 60;

    let with_store = allocated(&program, true);
    let without = allocated(&program, false);

    // A key made of the listing would hold all of it (and each copy made on the way).
    assert!(
        with_store < without + listing,
        "{with_store} bytes with the store, {without} without"
    );
}
