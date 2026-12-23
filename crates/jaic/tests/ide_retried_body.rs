//! A body that failed and is lowered again while something else holds a place in the facts.
//! Ours: editor (IDE) facts of a body jaic lowers again
use std::sync::Arc;

use jaic::ide::{IdeFacts, IdeRoot};
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};
use jaic::source::{FileId, Span};

/// `broken` fails after recording a use of `kept`; `unused` is a polymorphic procedure nothing
/// calls, so only its sketch reaches `broken` again.
const SOURCE: &str = "\
broken :: () {
    kept := 1;
    other := kept;
    z: int = \"text\";
}

unused :: (a: $T) {
    broken();
}

main :: () {
    broken();
}
";

#[test]
fn a_sketch_leaves_the_facts_of_a_failed_body_it_reaches() {
    let stdlib = test_support::repo::stdlib();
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

    assert!(
        !compiler.ide_check_all().is_empty(),
        "`broken` has an error"
    );

    let file = (0..compiler.src.sources.len() as u32)
        .map(FileId)
        .find(|&f| &*compiler.src.sources.get(f).text == SOURCE)
        .expect("the program's file");
    let start = SOURCE.find("= kept").expect("the use") as u32 + 2;
    let used = Span {
        file,
        start,
        end: start + 4,
    };
    let resolved = |compiler: &Compiler| compiler.ide_entities_at(used).len();

    assert_eq!(resolved(&compiler), 1);

    compiler.ide_sketch_polymorphs();

    assert_eq!(
        resolved(&compiler),
        1,
        "the sketch took the body's facts with it"
    );
}
