//! Cranelift takes `#asm` blocks of only the processor queries and leaves every other block to
//! LLVM: it reports it as unsupported, at its function.
use std::sync::Arc;

use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic::target::TargetCpu;
use test_support::TempDir;

fn program(source: &str) -> Compiler {
    let mut options = Options::host();

    options.cpu = TargetCpu::X64;
    options.runtime_support = false;
    let mut fs = VirtualFs::default();

    // Failed checks name their source file, so the program comes from one.
    fs.insert("/app/main.jai", source.as_bytes());
    let mut c = Compiler::new(options, Arc::new(fs));

    if let Err(e) = c.compile_sources(&[ProgramSource::File("/app/main.jai".into())]) {
        panic!("{}", e.render(&c.src.sources));
    }

    c.collect_debug_types();
    c
}

fn emit(source: &str) -> Result<Vec<std::path::PathBuf>, jaic_cranelift::Error> {
    let c = program(source);
    let dir = TempDir::new("cranelift-asm");

    jaic_cranelift::emit_objects(
        &mut c.out.program.clone(),
        &jaic_native::Options {
            target: Some("x86_64-unknown-linux-gnu".parse().unwrap()),
            ..Default::default()
        },
        &dir.join("asm.o"),
    )
}

#[test]
fn blocks_of_processor_queries_are_written() {
    emit(include_str!("../../../tests/compiler/semantics/cpuid.jai")).unwrap();
}

#[test]
fn a_block_is_unsupported_and_says_where() {
    let error = emit(include_str!(
        "../../../tests/compiler/semantics/x86-machine.jai"
    ))
    .expect_err("Cranelift has no such instruction");

    assert!(
        matches!(
            error,
            jaic_cranelift::Error::Unsupported {
                place: Some(_),
                ..
            }
        ),
        "{error}"
    );
    assert!(error.to_string().contains("`#asm` block"), "{error}");
}
