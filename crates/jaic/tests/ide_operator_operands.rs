//! An operator that runs an overload is a use of that overload, and its token ends where the
//! operand after it starts: go to definition on that operand reaches the operand.
//!
//! Ours: editor (IDE) facts and lookups of jaic
use std::sync::Arc;

use jaic::ide::{IdeFacts, IdeRoot};
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};
use jaic::source::FileId;

const SOURCE: &str = "\
V :: struct {
    x: float;
}

operator - :: (a: V) -> V {
    return .{ -a.x };
}

operator * :: (a: V, b: V) -> V {
    return .{ a.x * b.x };
}

main :: () {
    value: V;
    negated := -value;
    product := value *-value;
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

fn at(text: &str) -> u32 {
    SOURCE.find(text).expect("occurrence") as u32
}

fn definition(c: &mut Compiler, file: FileId, offset: u32) -> Vec<u32> {
    c.ide_definition(file, offset)
        .into_iter()
        .map(|s| s.start)
        .collect()
}

#[test]
fn the_operand_after_a_unary_operator_goes_to_the_operand() {
    let (mut c, file) = compile();
    let operand = at("-value;") + 1;

    assert_eq!(definition(&mut c, file, operand), [at("value: V")]);
}

#[test]
fn the_operand_after_a_binary_operator_goes_to_the_operand() {
    let (mut c, file) = compile();
    let operand = at("*-value") + 2;

    assert_eq!(definition(&mut c, file, operand), [at("value: V")]);
}

#[test]
fn the_operator_itself_goes_to_its_overload() {
    let (mut c, file) = compile();

    assert_eq!(
        definition(&mut c, file, at("-value;")),
        [at("operator - ::")]
    );
}
