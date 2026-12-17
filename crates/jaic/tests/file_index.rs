//! Ours: how jaic's own caches and records behave
//! Loaded files are found by id and by scope through an index, not by scanning the list.
//! Ours: jaic's own lookup tables for loaded files.
use std::path::Path;
use std::sync::Arc;

use jaic::sema::{Compiler, Options, VirtualFs};
use jaic::source::FileId;

#[test]
fn every_loaded_file_is_found_by_its_id_and_its_scope() {
    let mut fs = VirtualFs::default();

    fs.insert(
        "/main.jai",
        "#load \"a.jai\"; #load \"b.jai\"; main :: () { }".as_bytes(),
    );
    fs.insert("/a.jai", "a :: 1;".as_bytes());
    fs.insert("/b.jai", "b :: 2;".as_bytes());

    let mut options = Options::host();

    options.runtime_support = false;
    let mut compiler = Compiler::new(options, Arc::new(fs));

    compiler
        .compile_program(Path::new("/main.jai"))
        .map_err(|e| e.render(&compiler.src.sources))
        .unwrap();

    let files = &compiler.src.files;

    assert!(files.len() >= 3);

    for (at, info) in files.iter().enumerate() {
        let by_id = compiler.src.file_info(info.id).expect("found by id");
        let by_scope = compiler
            .src
            .file_of_scope(info.scope)
            .expect("found by scope");

        assert!(std::ptr::eq(by_id, std::ptr::from_ref(&files[at])));
        assert!(std::ptr::eq(by_scope, std::ptr::from_ref(&files[at])));
    }

    assert!(compiler.src.file_info(FileId(u32::MAX)).is_none());
}
