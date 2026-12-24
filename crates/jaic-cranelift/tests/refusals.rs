//! Everything this backend refuses is found before any function is compiled, while the program is
//! whole for LLVM: lowering then has nothing left to refuse, so each function's body can be freed
//! as soon as it is compiled.
use std::sync::Arc;

use jaic::ir::{AggLayout, CAbi, CallInst, Callee, Conv, Inst, Intrinsic, IntrinsicInst, Sig, Ty};
use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic::target::TargetCpu;
use test_support::TempDir;

/// A program whose `main` is the only function with a body.
fn program() -> Compiler {
    let mut options = Options::host();

    options.cpu = TargetCpu::X64;
    options.runtime_support = false;
    let mut fs = VirtualFs::default();

    fs.insert(
        "/app/main.jai",
        "main :: () { x := 1; x += 2; }\n".as_bytes(),
    );
    let mut c = Compiler::new(options, Arc::new(fs));

    if let Err(e) = c.compile_sources(&[ProgramSource::File("/app/main.jai".into())]) {
        panic!("{}", e.render(&c.src.sources));
    }

    c.collect_debug_types();
    c
}

/// Adds `inst` to the first function with a body and emits the program for `target`: what is
/// refused, and whether the program is still whole.
fn refused(target: &str, make: impl Fn(&mut jaic::ir::Func) -> Inst) -> (String, bool) {
    let mut c = program();
    let program = &mut c.out.program;
    let func = program
        .funcs
        .iter_mut()
        .flatten()
        .find(|f| !f.blocks.is_empty())
        .expect("a function with a body");
    let inst = make(func);

    func.blocks[0].insts.push(inst);
    let dir = TempDir::new("cranelift-refusals");
    let options = jaic_native::Options {
        target: Some(target.parse().unwrap()),
        ..Default::default()
    };
    let error = jaic_cranelift::emit_objects(program, &options, &dir.join("main.o"))
        .expect_err("the program is refused");
    let whole = program.funcs.iter().flatten().any(|f| !f.blocks.is_empty());

    match error {
        jaic_cranelift::Error::Unsupported {
            what, ..
        } => (what, whole),
        other @ jaic_cranelift::Error::Failed(_) => panic!("not refused as unsupported: {other}"),
    }
}

#[test]
fn a_random_instruction_of_an_odd_width_is_refused_before_lowering() {
    let (what, whole) = refused("x86_64-unknown-linux-gnu", |_| {
        Inst::Intrinsic(Box::new(IntrinsicInst {
            results: Vec::new(),
            op: Intrinsic::X86Random {
                seed: false,
                width: Ty::I8,
            },
            args: Vec::new(),
        }))
    });

    assert!(what.contains("random instruction"), "{what}");
    assert!(whole, "the program lost its bodies");
}

#[test]
fn a_call_signature_the_abi_cannot_lower_is_refused_before_lowering() {
    let (what, whole) = refused("x86_64-pc-windows-msvc", |func| {
        func.vals.push(Ty::Ptr);

        let target = jaic::ir::Val(func.vals.len() as u32 - 1);
        let sig = Sig {
            params: vec![Ty::Ptr, Ty::Ptr],
            returns: Vec::new(),
            conv: Conv::C,
            c_varargs: false,
            c_fixed: 0,
            c_abi: Some(Box::new(CAbi {
                params: vec![None, None],
                ret: Some(AggLayout {
                    size: 16,
                    align: 8,
                    member_align: 8,
                    fields: vec![(0, Ty::F32), (4, Ty::F32), (8, Ty::F32), (12, Ty::F32)],
                }),
                ret_indirect: false,
                ret_after_this: true,
                extend: Vec::new(),
                ret_extend: None,
            })),
        };

        Inst::Call(Box::new(CallInst {
            results: Vec::new(),
            callee: Callee::Indirect(target, Box::new(sig)),
            args: vec![target, target],
            hint: jaic::ir::InlineHint::default(),
        }))
    });

    assert!(what.contains("Microsoft C++ member function"), "{what}");
    assert!(whole, "the program lost its bodies");
}
