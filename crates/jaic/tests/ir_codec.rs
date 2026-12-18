//! The functions of a compiled program are written to bytes and read back unchanged.
//! Ours: the binary form of the IR the compiler keeps between runs
use std::path::PathBuf;
use std::sync::Arc;

use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};

#[test]
fn every_function_of_a_program_reads_back_as_it_was_written() {
    let dir = test_support::TempDir::new("ir-codec");
    let entry: PathBuf = dir.join("program.jai");
    let stdlib = test_support::repo::root().join("stdlib");

    std::fs::write(
        &entry,
        "#import \"Basic\";\nmain :: () { x := 1.5; print(\"% %\\n\", x * 2, \"hi\".count); }\n",
    )
    .unwrap();

    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);

    let mut compiler = Compiler::new(options, Arc::new(NativeFs));

    compiler
        .begin_sources(&[ProgramSource::File(entry)])
        .and_then(|()| compiler.finish_program())
        .expect("the program compiles");

    let mut checked = 0;

    for func in compiler.out.program.funcs.iter().flatten() {
        let bytes = jaic_codec::to_bytes(func);
        let back: jaic::ir::Func = jaic_codec::from_bytes(&bytes).expect("the function reads back");

        assert_eq!(back.listing(), func.listing());
        assert_eq!(back.blocks.len(), func.blocks.len());
        assert!(
            back.blocks
                .iter()
                .zip(&func.blocks)
                .all(|(a, b)| a.terminated() == b.terminated())
        );
        checked += 1;
    }

    assert!(checked > 100, "{checked} functions");
    assert!(jaic_codec::from_bytes::<jaic::ir::Func>(&[1, 2, 3]).is_none());
}
