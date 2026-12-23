//! Ours: what the x86-64 lowering tests share: hand-built programs whose last function is the
//! entry.
#![allow(dead_code, reason = "each test file uses its own part of these")]

use jaic::ir::{Builder, Conv, Func, FuncId, Program, Sig, Ty, Val};
use test_support::direct::export_entry;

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

/// A program of `funcs`; the last is the entry, exported as `jaic_main`.
pub(crate) fn program(funcs: Vec<(&str, Sig, Body)>) -> Program {
    let mut program = Program::default();
    let ids: Vec<FuncId> = funcs
        .iter()
        .enumerate()
        .map(|(i, (name, sig, _))| {
            program.reserve_func_with_sig((*name).into(), sig.clone(), 0x200 + i as u64)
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

/// `v` through memory, so the lowering cannot fold it as a constant.
pub(crate) fn opaque(b: &mut Builder, ty: Ty, v: Val) -> Val {
    let s = b.slot(8, 8);
    let p = b.slot_addr(s);

    b.store(ty, p, v);
    b.load(ty, p)
}
