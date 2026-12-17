//! A document edited and edited back does not leave memory behind: the bytes the server holds
//! after the last of twelve rounds of an edit and its exact undo (a token edit and quick fixes, with the
//! requests an editor makes in between) are within half a percent of those after the second.
//!
//! A test binary of its own: it counts every allocation of the process.
use std::alloc::System;
use std::path::{Path, PathBuf};

use jaic::memory_limit::{CountingAllocator, arm, live};

#[global_allocator]
static ALLOCATOR: CountingAllocator<System> = CountingAllocator(System);

#[path = "../examples/support/typing_session.rs"]
#[allow(
    dead_code,
    unused_imports,
    reason = "the checker serves other includers too"
)]
mod checker;
#[path = "../examples/support/typing_files.rs"]
mod typing_files;

use checker::Input;

/// Rounds of edit and undo, the first two of which fill the server's caches.
const CYCLES: usize = 12;

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

#[test]
fn edit_and_undo_cycles_do_not_grow_the_server() {
    let handle = std::thread::Builder::new()
        .stack_size(1 << 29)
        .spawn(|| {
            let root = repository();
            let stdlib = root.join("stdlib");
            let environment = || typing_files::native_environment(stdlib.clone());
            let opened =
                typing_files::read_file_input(&root.join("tests/lsp/incremental/main.jai"))
                    .expect("readable fixture");
            let input = Input {
                setup: opened.setup,
                docs: opened.docs,
                environment: &environment,
            };

            arm(usize::MAX / 2);
            checker::undo_cycles(&input, CYCLES, 24, &live)
        })
        .unwrap();
    let bytes = handle.join().unwrap();

    assert_eq!(bytes.len(), CYCLES, "every cycle ran");
    eprintln!("live bytes after each cycle: {bytes:?}");
    let (early, late) = (bytes[1], bytes[CYCLES - 1]);

    assert!(
        late <= early + early / 200,
        "the server holds {late} bytes after {CYCLES} cycles, {early} after 2: {bytes:?}"
    );
}
