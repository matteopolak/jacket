//! The bounds check of a view compares the index and the sign of the count, and reports both
//! failures from one place.
use std::sync::Arc;

use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic_llvm::{OptLevel, emit_object};
use test_support::TempDir;

/// How many blocks of the unoptimized code of `get` in `source` stop the program.
fn traps(name: &str, source: &str) -> usize {
    let mut options = Options::host();

    options.runtime_support = false;
    options.stack_trace = false;
    let mut compiler = Compiler::new(options, Arc::new(VirtualFs::default()));

    compiler
        .compile_sources(&[ProgramSource::String(source.into())])
        .unwrap();
    let directory = TempDir::new(name);
    let ir = directory.join("view.ll");

    emit_object(
        &mut compiler.out.program,
        &jaic_llvm::Options {
            opt_level: OptLevel::O0,
            emit_ir: Some(ir.clone()),
            ..Default::default()
        },
        &directory.join("view.o"),
    )
    .unwrap();

    let ir = std::fs::read_to_string(ir).unwrap();
    let (_, get) = ir
        .split("\ndefine ")
        .find_map(|function| function.split_once("@get("))
        .expect("`get` is in the module");

    // The function ends at the first brace on a line of its own.
    get.split("\n}")
        .next()
        .unwrap()
        .matches("call void @llvm.trap")
        .count()
}

#[test]
fn a_view_has_as_many_failure_blocks_as_an_array() {
    let read = |ty: &str| {
        format!("#program_export \"get\"\nget :: (v: {ty}, i: int) -> int {{ return v[i]; }}\n")
    };

    assert_eq!(
        traps("traps-view", &read("[] int")),
        traps("traps-array", &read("[4] int"))
    );
}
