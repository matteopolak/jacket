//! `multiply_64bits_with_overflow` compiles to one widening multiply: `umulh` on
//! arm64, `mul` on x86-64, with no split into 32-bit halves.
use std::sync::Arc;

use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic::target::{Target, TargetCpu};
use jaic_llvm::{OptLevel, emit_object};
use test_support::{TempDir, ir, process::checked, toolchain};

fn disassembly(triple: &str, cpu: TargetCpu) -> String {
    let mut options = Options::host();

    options.cpu = cpu;
    options.runtime_support = false;
    options.stack_trace = false;
    let mut compiler = Compiler::new(options, Arc::new(VirtualFs::default()));

    if let Err(e) = compiler.compile_sources(&[ProgramSource::String(
        include_str!("../../../tests/compiler/semantics/multiply-wide.jai").into(),
    )]) {
        panic!("{}", e.render(&compiler.src.sources));
    }

    let dir = TempDir::new("multiply-wide-llvm");
    let object = dir.join("multiply.o");

    emit_object(
        &mut compiler.out.program,
        &jaic_llvm::Options {
            target: Some(Target::parse(triple).unwrap()),
            opt_level: OptLevel::O2,
            ..Default::default()
        },
        &object,
    )
    .unwrap();

    checked(toolchain::command("llvm-objdump").arg("-d").arg(&object))
}

#[test]
fn arm64_uses_umulh() {
    if !toolchain::require_all(&["llvm-objdump"]) {
        return;
    }

    ir::assert_single_widening_multiply(
        &disassembly("aarch64-unknown-linux-gnu", TargetCpu::Arm64),
        true,
        false,
    );
}

#[test]
fn x86_64_uses_one_multiply() {
    if !toolchain::require_all(&["llvm-objdump"]) {
        return;
    }

    ir::assert_single_widening_multiply(
        &disassembly("x86_64-unknown-linux-gnu", TargetCpu::X64),
        false,
        false,
    );
}
