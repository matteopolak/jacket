//! Ours: the x86-64 text assembly of operations whose result another instruction already gave.
use jaic::ir::{BinOp, Callee, ConvOp, Ty};
use jaic::target::{Target, TargetCpu, TargetOs};
use test_support::direct::{Input, Via, same_as_interp};
use x64_common::{opaque, program, sig};

mod x64_common;

/// A 32-bit operation clears the upper half of its register, and a multiplication by one changes
/// nothing, so neither is followed or written as an instruction of its own.
#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn operations_that_need_no_second_instruction_get_none() {
    let p = program(vec![
        (
            "mix",
            sig(&[Ty::I32], &[Ty::I32]),
            Box::new(|b, _| {
                let mut v = b.param(0);

                for op in [
                    BinOp::Add,
                    BinOp::Sub,
                    BinOp::Mul,
                    BinOp::And,
                    BinOp::Or,
                    BinOp::Xor,
                ] {
                    let seven = b.iconst(Ty::I32, 7);
                    let other = b.param(0);

                    v = b.bin(op, Ty::I32, v, seven);
                    v = b.bin(op, Ty::I32, v, other);
                }

                for op in [BinOp::Shl, BinOp::LShr] {
                    let three = b.iconst(Ty::I32, 3);

                    v = b.bin(op, Ty::I32, v, three);
                }

                let one = b.iconst(Ty::I64, 1);
                let wide = b.conv(ConvOp::ZExt, Ty::I32, Ty::I64, v);
                let same = b.bin(BinOp::Mul, Ty::I64, wide, one);
                let out = b.conv(ConvOp::Trunc, Ty::I64, Ty::I32, same);

                b.ret(vec![out]);
            }),
        ),
        (
            "main",
            sig(&[], &[Ty::I64]),
            Box::new(|b, ids| {
                let seven = b.iconst(Ty::I32, 7);
                let x = opaque(b, Ty::I32, seven);
                let r = b.call(Callee::Func(ids[0]), vec![x], &[Ty::I32]);
                let wide = b.conv(ConvOp::ZExt, Ty::I32, Ty::I64, r.get(0));

                b.ret(vec![wide]);
            }),
        ),
    ]);

    let host = Target::host();

    // Both allocators: the reference one is the second opinion.
    same_as_interp(Input::Program(p.clone()), host, Via::ReferenceObjects);
    same_as_interp(Input::Program(p.clone()), host, Via::Objects);
    let linux = Target::new(TargetOs::Linux, TargetCpu::X64);
    let text = test_support::direct::build(Input::Program(p.clone()), linux, Via::Objects).unwrap();
    let text = test_support::direct::disassemble(&text).unwrap();
    // The function with the operations.
    let mix = text.split(".type ").find(|f| f.contains("addl")).unwrap();
    let mix = &mix[..mix.find("\tret").unwrap()];
    // `movl %eax, %eax` and its like: the zero-extension a 32-bit operation has already done.
    let again = mix
        .lines()
        .filter(|l| {
            l.trim()
                .strip_prefix("movl\t")
                .and_then(|rest| rest.split_once(", "))
                .is_some_and(|(from, to)| from == to)
        })
        .count();

    // Only the truncation back to 32 bits extends.
    assert!(again <= 1, "{again} redundant extensions:\n{mix}");
    assert!(!mix.contains("imulq\t$1,"), "{mix}");
}
