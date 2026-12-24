//! How the LLVM lowering aligns by-value C aggregates on the stack of 32-bit targets, as Clang
//! does for the same C declarations.
use std::sync::Arc;

use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic::target::Target;
use jaic_llvm::{OptLevel, emit_object};
use test_support::{TempDir, ir};

/// The unoptimized LLVM IR of `source` built for `triple`.
fn llvm_ir(triple: &str, source: &str) -> String {
    let dir = TempDir::new(&format!("c-abi-{triple}"));
    let target = Target::parse(triple).unwrap();
    let mut options = Options::host();

    options.runtime_support = false;
    target.apply(&mut options);
    let mut compiler = Compiler::new(options, Arc::new(VirtualFs::default()));

    if let Err(e) = compiler.compile_sources(&[ProgramSource::String(source.into())]) {
        panic!("{}", e.render(&compiler.src.sources));
    }

    let options = jaic_llvm::Options {
        target: Some(target),
        opt_level: OptLevel::O0,
        emit_ir: Some(dir.join("out.ll")),
        ..Default::default()
    };

    emit_object(&mut compiler.out.program, &options, &dir.join("out.o")).unwrap();
    std::fs::read_to_string(dir.join("out.ll")).unwrap()
}

/// `struct { _Alignas(16) long long x; long long y; }`: Clang passes it `byval ... align 4`.
#[test]
fn i686_passes_an_over_aligned_struct_at_4_bytes() {
    let text = llvm_ir(
        "i686-unknown-linux-gnu",
        r#"
S :: struct { x: s64 #align 16; y: s64; }
#program_export "take"
take :: (n: s32, s: S) #c_call {}
"#,
    );

    ir::assert_function_contains(&text, "take", "byval([16 x i8]) align 4");
}
