//! Ours: what the arm64 lowering tests share: hand-built programs whose entry folds many results
//! into the one integer it returns, run on arm64 Linux through `same_as_interp`.
#![allow(dead_code, reason = "each test file uses its own part of these")]

use jaic::ir::{BinOp, Builder, CmpOp, Conv, ConvOp, Func, FuncId, Program, Sig, Ty, Val};
use jaic::target::{Target, TargetCpu, TargetOs};
use test_support::direct::{Input, Via, export_entry, same_as_interp};

pub(crate) fn sig(params: &[Ty], returns: &[Ty]) -> Sig {
    Sig {
        params: params.to_vec(),
        returns: returns.to_vec(),
        conv: Conv::Jai,
        c_varargs: false,
        c_fixed: 0,
        c_abi: None,
    }
}

pub(crate) type Body = Box<dyn Fn(&mut Builder, &[FuncId])>;

/// A program of `funcs` (name, signature, body); the last is the entry.
pub(crate) fn program(funcs: Vec<(&str, Sig, Body)>) -> Program {
    program_with(Program::default(), funcs)
}

pub(crate) fn program_with(mut program: Program, funcs: Vec<(&str, Sig, Body)>) -> Program {
    let ids: Vec<FuncId> = funcs
        .iter()
        .enumerate()
        .map(|(i, (name, sig, _))| {
            program.reserve_func_with_sig((*name).into(), sig.clone(), 0x100 + i as u64)
        })
        .collect();

    for (i, (name, sig, body)) in funcs.iter().enumerate() {
        let mut b = Builder::new((*name).into(), sig.clone());

        body(&mut b, &ids);
        let func: Func = b.finish();

        program.funcs[ids[i].0 as usize] = Some(func);
    }

    export_entry(&mut program, *ids.last().unwrap());
    program
}

pub(crate) fn main_only(body: impl Fn(&mut Builder, &[FuncId]) + 'static) -> Program {
    program(vec![("main", sig(&[], &[Ty::I64]), Box::new(body))])
}

pub(crate) fn arm64() -> Target {
    Target::new(TargetOs::Linux, TargetCpu::Arm64)
}

/// Runs `program` on both register allocators: the reference one is the second opinion.
pub(crate) fn check(program: Program) {
    same_as_interp(
        Input::Program(program.clone()),
        arm64(),
        Via::TextAsmReference,
    );
    same_as_interp(Input::Program(program), arm64(), Via::TextAsm);
}

/// `v` of `ty` as the 64-bit integer the result fold takes: zero-extended, floats by their bits.
/// Every NaN is folded as 1: the sign and payload of a NaN an operation makes differ between
/// x86-64 (where the interpreter runs) and arm64.
pub(crate) fn widen(b: &mut Builder, ty: Ty, v: Val) -> Val {
    let bits = match ty {
        Ty::I64 => return v,
        Ty::Ptr => return b.conv(ConvOp::Bitcast, Ty::Ptr, Ty::I64, v),
        Ty::F64 => b.conv(ConvOp::Bitcast, Ty::F64, Ty::I64, v),
        Ty::F32 => {
            let i = b.conv(ConvOp::Bitcast, Ty::F32, Ty::I32, v);

            b.conv(ConvOp::ZExt, Ty::I32, Ty::I64, i)
        }
        _ => return b.conv(ConvOp::ZExt, ty, Ty::I64, v),
    };
    // bits * (1 - nan) + nan
    let nan = b.cmp(CmpOp::FNe, ty, v, v);
    let nan = b.conv(ConvOp::ZExt, Ty::I8, Ty::I64, nan);
    let one = b.iconst(Ty::I64, 1);
    let keep = b.bin(BinOp::Sub, Ty::I64, one, nan);
    let kept = b.bin(BinOp::Mul, Ty::I64, bits, keep);

    b.bin(BinOp::Add, Ty::I64, kept, nan)
}

/// `acc * 1000003 + x` over every `(ty, value)`: one integer that changes when any value does.
pub(crate) fn fold(b: &mut Builder, vals: &[(Ty, Val)]) -> Val {
    let mut acc = b.iconst(Ty::I64, 7);

    for &(ty, v) in vals {
        let w = widen(b, ty, v);
        let k = b.iconst(Ty::I64, 1_000_003);
        let m = b.bin(BinOp::Mul, Ty::I64, acc, k);

        acc = b.bin(BinOp::Add, Ty::I64, m, w);
    }

    acc
}

/// A body that computes `vals` and returns their fold.
pub(crate) fn folded(f: impl Fn(&mut Builder) -> Vec<(Ty, Val)> + 'static) -> Program {
    main_only(move |b, _| {
        let vals = f(b);
        let r = fold(b, &vals);

        b.ret(vec![r]);
    })
}
