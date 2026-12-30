//! What the compiler's entity and scope tables hold while a program is compiled: the entries
//! and less than a chunk's room, never a doubled buffer.
//!
//! Ours: jaic's internals: interpreter, memory, IR and compile limits
use std::sync::Arc;

use jaic::sema::scope::{Entity, Scope};
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};

#[test]
fn entities_and_scopes_hold_little_beyond_what_they_contain() {
    let dir = test_support::TempDir::new("table-memory");
    let entry = dir.join("program.jai");
    let stdlib = test_support::repo::root().join("stdlib");
    let mut options = Options::host();

    std::fs::write(
        &entry,
        "#import \"Basic\";\nmain :: () { print(\"% %\\n\", \"hi\", 1); }\n",
    )
    .unwrap();
    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let mut compiler = Compiler::new(options, Arc::new(NativeFs));

    compiler
        .begin_sources(&[ProgramSource::File(entry)])
        .and_then(|()| compiler.finish_program())
        .unwrap();

    let entities = &compiler.ns.entities;
    let scopes = &compiler.ns.scopes;
    let used = entities.len() * size_of::<Entity>() + scopes.len() * size_of::<Scope>();
    let held = entities.bytes_held() + scopes.bytes_held();

    println!(
        "{} entities, {} scopes: {used} bytes used, {held} held",
        entities.len(),
        scopes.len()
    );
    assert!(entities.len() > 1_000 && scopes.len() > 1_000);
    // A doubling vector holds up to twice what it contains; one chunk of each table is the most
    // that is unused here.
    let room = 1024 * (size_of::<Entity>() + size_of::<Scope>()) + 64 * 1024;

    assert!(held <= used + room, "{held} bytes held for {used} used");
}
