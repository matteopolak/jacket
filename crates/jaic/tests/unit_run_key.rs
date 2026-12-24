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
    // Without a name for the state of the library nothing is stored or looked up.
    options.library_state = Some(1);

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

/// The bytes the store adds to compiling a program with a run of `run` statements and
/// `unrun` statements in a procedure nothing calls.
fn added_by_store(run: usize, unrun: usize) -> u64 {
    let body = |statements| format!("{{\n    x := 0;\n{}}}", "    x += 1;\n".repeat(statements));
    let program = format!(
        "#import \"Basic\";\n#run {}\nunrun :: () {}\nmain :: () {{}}\n",
        body(run),
        body(unrun),
    );

    allocated(&program, true).saturating_sub(allocated(&program, false))
}

/// One test: the count is process-wide.
#[test]
fn the_key_of_a_run_of_generated_code_is_not_made_of_its_text() {
    let listing = 30_000 * 60;

    // The store also reads the source and the library, at a cost that differs by system: the
    // same statements where no run holds them cost all of that and no key of a run.
    let held = added_by_store(30_000, 1);
    let apart = added_by_store(1, 30_000);

    // A key made of the listing would hold all of it (and each copy made on the way).
    assert!(
        held < apart + listing,
        "the store adds {held} bytes with the statements in the run, {apart} with them apart"
    );
}
