//! jaic's `-O2` pass list: LLVM's `default<O2>` without the passes that cost compile time and gain
//! nothing on the benchmarks, with the loop unroller that matters kept.
use std::sync::Arc;

use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic_llvm::{OptLevel, emit_object};
use test_support::TempDir;

#[test]
fn the_o2_list_leaves_out_the_passes_that_do_not_pay() {
    let list = OptLevel::O2.pipeline().unwrap();

    for pass in [
        "mldst-motion",
        "loop-unroll-full",
        "openmp-opt",
        "coro-early",
        "ee-instrument",
        "cg-profile",
    ] {
        assert!(!list.contains(pass), "`{pass}` is in the -O2 list");
    }

    // The one unroller left unrolls fixed-count loops and shortens the others.
    assert!(list.contains("loop-unroll<O2>"));
    assert!(list.contains("loop-vectorize"));
    assert!(list.contains("gvn<>"));
}

#[test]
fn the_o2_list_runs_and_still_unrolls_a_fixed_count_loop() {
    let mut options = Options::host();

    options.runtime_support = false;
    let mut c = Compiler::new(options, Arc::new(VirtualFs::default()));

    if let Err(e) = c.compile_sources(&[ProgramSource::String(
        "main :: () {}\n#program_export \"sum4\"\nsum4 :: (p: *s64) -> s64 #c_call {\n    total: s64;\n    for 0..3 total += p[it];\n    return total;\n}\n".into(),
    )]) {
        panic!("{}", e.render(&c.src.sources));
    }

    let dir = TempDir::new("o2-pipeline");
    let ir = dir.join("after.ll");

    emit_object(
        &c.out.program,
        &jaic_llvm::Options {
            opt_level: OptLevel::O2,
            codegen: jaic_llvm::Codegen {
                ir_after: Some(ir.clone()),
                ..Default::default()
            },
            ..Default::default()
        },
        &dir.join("o2.o"),
    )
    .unwrap();

    let text = std::fs::read_to_string(&ir).unwrap();

    assert!(
        !text.contains("llvm.loop"),
        "the loop was not unrolled:\n{text}"
    );
}

/// A loop with a stride known only at run time and a trip count that depends on it. Interleaving
/// its scalar form needs a division before the loop and gains nothing for the many short trips
/// (the sieve of Eratosthenes), so the `AArch64` default of interleaving scalar loops by four is off.
#[test]
fn a_scalar_loop_with_a_run_time_stride_is_not_interleaved() {
    let mut options = Options::host();

    options.runtime_support = false;
    options.null_pointer_check = false;
    options.array_bounds_check = false;
    let mut c = Compiler::new(options, Arc::new(VirtualFs::default()));

    if let Err(e) = c.compile_sources(&[ProgramSource::String(
        "main :: () {}\n#program_export \"mark\"\nmark :: (p: *u8, from: s64, step: s64) #c_call {\n    if step < 2 step = 2;\n    if step > 30000000 step = 30000000;\n    at := from;\n    while at <= 30000000 {\n        p[at] = 1;\n        at += step;\n    }\n}\n".into(),
    )]) {
        panic!("{}", e.render(&c.src.sources));
    }

    let dir = TempDir::new("scalar-interleave");

    for triple in [
        "aarch64-apple-darwin",
        "aarch64-unknown-linux",
        "x86_64-unknown-linux",
    ] {
        let ir = dir.join(format!("{triple}.ll"));
        let target: jaic::target::Target = triple.parse().unwrap();

        emit_object(
            &c.out.program,
            &jaic_llvm::Options {
                opt_level: OptLevel::O2,
                target: Some(target),
                codegen: jaic_llvm::Codegen {
                    ir_after: Some(ir.clone()),
                    ..Default::default()
                },
                ..Default::default()
            },
            &dir.join(format!("{triple}.o")),
        )
        .unwrap();

        let text = std::fs::read_to_string(&ir).unwrap();

        assert!(
            !text.contains("vector.body") && !text.contains("udiv"),
            "{triple}: the loop was interleaved:\n{text}"
        );
    }
}
