//! A constant bound to another declaration (`X :: Y;`) is its own name: go to definition and
//! references stop at the `X :: Y;` line, and the `Y` on that line reaches `Y`. Features that
//! need the procedure itself still get it.
//!
//! Ours: editor (IDE) facts and lookups of jaic
use std::sync::Arc;

use jaic::ide::{IdeFacts, IdeRoot};
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};
use jaic::source::{FileId, Span};

const SOURCE: &str = "\
half_fast :: (x: float) -> float {
    return x * 0.5;
}

half :: half_fast;

Vec :: struct {
    x: float;
}

Point :: Vec;

limit :: 16;
cap :: limit;

main :: () {
    a := half(1.0);
    p: Point;
    n := cap;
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

/// Where go to definition from the first occurrence of `text` lands.
fn definition(c: &mut Compiler, file: FileId, text: &str) -> Vec<u32> {
    c.ide_definition(file, nth(text, 0))
        .into_iter()
        .map(|s| s.start)
        .collect()
}

#[test]
fn a_use_of_an_alias_goes_to_the_alias() {
    let (mut c, file) = compile();

    assert_eq!(definition(&mut c, file, "half(1.0)"), [nth("half ::", 0)]);
    assert_eq!(definition(&mut c, file, "Point;"), [nth("Point ::", 0)]);
    assert_eq!(definition(&mut c, file, "cap;"), [nth("cap ::", 0)]);
}

#[test]
fn the_target_of_an_alias_reaches_its_declaration() {
    let (mut c, file) = compile();

    assert_eq!(
        definition(&mut c, file, "half_fast;"),
        [nth("half_fast ::", 0)]
    );
    assert_eq!(definition(&mut c, file, "Vec;"), [nth("Vec ::", 0)]);
    assert_eq!(definition(&mut c, file, "limit;"), [nth("limit ::", 0)]);
}

#[test]
fn references_to_an_alias_exclude_its_target() {
    let (c, file) = compile();
    let spans = |text: &str| -> Vec<u32> {
        c.ide_references(file, nth(text, 0))
            .into_iter()
            .map(|(s, _)| s.start)
            .collect()
    };

    assert_eq!(spans("half ::"), [nth("half ::", 0), nth("half(1.0)", 0)]);
    assert_eq!(
        spans("half_fast ::"),
        [nth("half_fast ::", 0), nth("half_fast;", 0)]
    );
    assert_eq!(spans("Point ::"), [nth("Point ::", 0), nth("Point;", 0)]);
    assert_eq!(spans("Vec ::"), [nth("Vec ::", 0), nth("Vec;", 0)]);
}

#[test]
fn a_call_through_an_alias_still_names_the_procedure() {
    let (c, file) = compile();
    let at = nth("half(1.0)", 0);
    let procs = c.ide_procs_named_at(Span {
        file,
        start: at,
        end: at + 4,
    });

    assert_eq!(procs.len(), 1);
}
