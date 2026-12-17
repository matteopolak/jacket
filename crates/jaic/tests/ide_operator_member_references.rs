//! A field read or written through an indexing operator (`b[2].deleted`, where `operator *[]`
//! returns a pointer to the element) is a use of that field: references and renames reach it.
//!
//! Ours: editor (IDE) facts and lookups of jaic
use std::sync::Arc;

use jaic::ide::{IdeFacts, IdeRoot};
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};
use jaic::source::FileId;

const SOURCE: &str = "\
Bucket :: struct(T: Type) {
    items: [4] T;
}

operator *[] :: (b: *Bucket, i: int) -> *b.T {
    return *b.items[i];
}

Thing :: struct {
    deleted: bool;
    n: int;
}

main :: () {
    b: Bucket(Thing);
    b[2].deleted = true;
    b[2].n += 5;
    d := b.items[2].deleted;
}
";

fn compile() -> (Compiler, FileId) {
    let stdlib = test_support::repo::root().join("stdlib");
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let mut compiler = Compiler::new(options, Arc::new(NativeFs));
    let mut ide = IdeFacts::new(vec![IdeRoot::Virtual]);

    ide.lint = true;
    compiler.ed.record(ide);
    let started = compiler
        .begin_sources(&[ProgramSource::String(SOURCE.to_owned())])
        .and_then(|()| compiler.finish_program());

    drop(started);
    let _ = compiler.ide_check_all();

    let file = (0..compiler.src.sources.len() as u32)
        .map(FileId)
        .find(|&f| &*compiler.src.sources.get(f).text == SOURCE)
        .expect("the program's file");

    (compiler, file)
}

fn nth(text: &str, n: usize) -> u32 {
    SOURCE.match_indices(text).nth(n).expect("occurrence").0 as u32
}

#[test]
fn a_field_used_through_an_indexing_operator_is_referenced() {
    let (compiler, file) = compile();
    let found: Vec<u32> = compiler
        .ide_references(file, nth("deleted", 0))
        .into_iter()
        .map(|(span, _)| span.start)
        .collect();
    let expected = [nth("deleted", 0), nth("deleted", 1), nth("deleted", 2)];

    println!("references: {found:?}, expected: {expected:?}");
    assert_eq!(found, expected);
}
