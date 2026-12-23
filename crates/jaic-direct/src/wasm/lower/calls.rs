//! Calls, returns and switches.
use jaic::abi::{ParamPlan, Passing, PieceTy, RetPlan};
use jaic::ir::{CallInst, Callee, Func, Sig, Term, Ty};
use jaic::layout::DataLayout;
use jaic_object::{SymId, WasmTy};

use super::{LlvmCall, Lower, int_ops};
use crate::func::calls::c_result_extension;
use crate::wasm::emit::{Emit, Mem, Op};

impl<E: Emit> Lower<'_, '_, E> {
    /// The signature of a call as the call site sees it: a variadic callee's declared parameters
    /// and the classes of the arguments after them.
    pub(super) fn callee_sig(&self, call: &CallInst) -> (Sig, Option<SymId>) {
        let (sig, sym) = match &call.callee {
            Callee::Func(id) => (
                self.sh
                    .program
                    .func_sig(*id)
                    .expect("a called function has a signature"),
                Some(self.sh.symbols.func(*id)),
            ),
            Callee::Foreign(id) => (
                &self.sh.program.foreigns[id.0 as usize].sig,
                Some(self.sh.foreign(*id)),
            ),
            Callee::Indirect(_, sig) => (&**sig, None),
        };
        (super::call_site_sig(sig, call, self.f), sym)
    }

    pub(super) fn call(&mut self, call: &CallInst) {
        if let Callee::Foreign(id) = call.callee
            && let Some(op) = LlvmCall::parse(&self.sh.program.foreigns[id.0 as usize].symbol)
        {
            self.llvm_call(op, call);
            return;
        }

        if let Callee::Foreign(id) = call.callee
            && self.sh.foreign_mismatch(id)
        {
            self.e.op(Op::Unreachable);

            // Never reached; the results still need locals for the code after.
            for &r in &call.results {
                match self.wty(r) {
                    WasmTy::I32 => self.e.i32_const(0),
                    WasmTy::I64 => self.e.i64_const(0),
                    WasmTy::F32 => self.e.f32_const(0),
                    WasmTy::F64 => self.e.f64_const(0),
                }

                self.define(r);
            }

            return;
        }

        let (sig, sym) = self.callee_sig(call);
        let plan = self.sh.plan(&sig);
        let ty = self.sh.signature(&sig, &plan);
        let sret = matches!(plan.ret, RetPlan::Sret);
        let out = sig.out_index();
        let mut area = self.call_area;

        if sret && !plan.ret_after_this {
            self.push(call.args[out]);
        }

        for (i, p) in plan.params.iter().enumerate() {
            if plan.is_variadic_arg(i) {
                continue;
            }

            let arg = call.args[i];

            match p {
                ParamPlan::Scalar(_) => {
                    let extend = sig
                        .c_abi
                        .as_ref()
                        .filter(|_| sig.conv == jaic::ir::Conv::C)
                        .and_then(|abi| abi.extend.get(i).copied().flatten());

                    self.push_c(arg, extend);
                }
                ParamPlan::Agg(_, Passing::Registers(pieces)) => {
                    let pieces = pieces.clone();
                    let base = self.base(arg, false, 0);

                    for piece in pieces {
                        self.e.local_get(base.0);
                        self.e.mem(piece_load(piece.ty), base.1 + piece.offset);
                    }
                }
                ParamPlan::Agg(layout, _) => {
                    // A copy the callee may change.
                    area = area.next_multiple_of(layout.align.max(1));
                    self.frame_addr(area);
                    self.push(arg);
                    self.ptr_const(layout.size as i64);
                    self.e.memory_copy();
                    self.frame_addr(area);
                    area += layout.size;
                }
                ParamPlan::Dropped => {}
            }

            if sret && plan.ret_after_this && i == 0 {
                self.push(call.args[out]);
            }
        }

        if plan.variadic {
            let start = area.next_multiple_of(16);
            let mut at = start;

            for (i, p) in plan.params.iter().enumerate().skip(plan.fixed) {
                let arg = call.args[i];

                match p {
                    ParamPlan::Agg(layout, _) => {
                        at = at.next_multiple_of(layout.align.max(1));
                        self.frame_addr(at);
                        self.push(arg);
                        self.ptr_const(layout.size as i64);
                        self.e.memory_copy();
                        at += layout.size;
                    }
                    ParamPlan::Scalar(ty) => {
                        let (size, align) = vararg_cell(*ty, &self.sh.layout);

                        at = at.next_multiple_of(align);
                        self.e.local_get(self.fp);
                        self.push(arg);

                        let kind = match ty {
                            Ty::I8 | Ty::I16 | Ty::I32 => Mem::I32Store,
                            other => self.store_kind(*other),
                        };

                        self.e.mem(kind, at);
                        at += size;
                    }
                    ParamPlan::Dropped => {}
                }
            }

            self.frame_addr(start);
        }

        match (&call.callee, sym) {
            (Callee::Indirect(target, _), _) => {
                self.push(*target);
                let type_sym = self.sh.type_sym(&ty);

                self.e.call_indirect(&ty, type_sym, self.sh.extra.table);
            }
            (_, Some(sym)) => self.e.call(sym),
            _ => unreachable!("a direct call has a symbol"),
        }

        match &plan.ret {
            RetPlan::Scalars(_) => {
                for &r in call.results.iter().rev() {
                    self.define(r);
                }
            }
            RetPlan::Registers(_, pieces) => {
                let pieces = pieces.clone();
                let temps: Vec<u32> = pieces.iter().map(|p| self.temp(piece_ty(p.ty))).collect();

                for &t in temps.iter().rev() {
                    self.e.local_set(t);
                }

                let base = self.base(call.args[out], false, 0);

                for (piece, t) in pieces.iter().zip(temps) {
                    self.e.local_get(base.0);
                    self.e.local_get(t);
                    self.e.mem(piece_store(piece.ty), base.1 + piece.offset);
                }
            }
            RetPlan::Sret => {}
        }
    }

    /// An `llvm.*` procedure, written in place.
    fn llvm_call(&mut self, op: LlvmCall, call: &CallInst) {
        use jaic::ir::LlvmIntrinsic as L;

        let rty = call.results.first().map(|&r| self.ty(r));
        let f32 = rty == Some(Ty::F32);

        match op {
            LlvmCall::MemorySize => self.e.memory_size(),
            LlvmCall::MemoryGrow => {
                // (memory, pages): memory 0 is the only one.
                self.push(call.args[1]);
                self.e.memory_grow();
            }
            LlvmCall::Common(L::Trap | L::DebugTrap) => {
                self.e.op(Op::Unreachable);
                return;
            }
            LlvmCall::Common(
                f @ (L::Sqrt | L::Floor | L::Ceil | L::Trunc | L::FAbs | L::Nearest),
            ) => {
                self.push(call.args[0]);
                self.e.op(match (f, f32) {
                    (L::Sqrt, true) => Op::F32Sqrt,
                    (L::Floor, true) => Op::F32Floor,
                    (L::Ceil, true) => Op::F32Ceil,
                    (L::Trunc, true) => Op::F32Trunc,
                    (L::FAbs, true) => Op::F32Abs,
                    (_, true) => Op::F32Nearest,
                    (L::Sqrt, false) => Op::F64Sqrt,
                    (L::Floor, false) => Op::F64Floor,
                    (L::Ceil, false) => Op::F64Ceil,
                    (L::Trunc, false) => Op::F64Trunc,
                    (L::FAbs, false) => Op::F64Abs,
                    _ => Op::F64Nearest,
                });
            }
            LlvmCall::Common(L::CtPop) => {
                let ops = int_ops(self.wty(call.args[0]));

                self.push_zext(call.args[0]);
                self.e.op(ops.popcnt);
            }
            LlvmCall::Common(L::ByteSwap) => self.byte_swap_of(call.args[0]),
            LlvmCall::Common(L::BitReverse) => self.bit_reverse_of(call.args[0]),
        }

        for &r in call.results.iter().rev() {
            self.define(r);
        }
    }

    pub(super) fn ret(&mut self, b: u32) {
        let Term::Ret(values) = &self.f.blocks[b as usize].term else {
            unreachable!("a `Return` is a `Ret`");
        };

        match &self.plan.ret {
            RetPlan::Scalars(_) => {
                let extend = c_result_extension(&self.f.sig);

                for &v in values {
                    self.push_c(v, extend);
                }
            }
            RetPlan::Registers(_, pieces) => {
                for piece in pieces.clone() {
                    self.e.local_get(self.fp);
                    self.e
                        .mem(piece_load(piece.ty), self.ret_area + piece.offset);
                }
            }
            RetPlan::Sret => {}
        }

        if self.fp != super::NONE {
            self.e.local_get(self.sp0);
            self.e.global_set(self.sh.extra.stack_pointer);
        }

        self.e.op(Op::Return);
    }

    pub(super) fn switch(&mut self, b: u32, depths: &[u32]) {
        let Term::Switch {
            value,
            cases,
            ..
        } = &self.f.blocks[b as usize].term
        else {
            unreachable!("a `Switch` is a switch");
        };
        let w = self.wty(*value);
        let ops = int_ops(w);
        let default = *depths.last().expect("a switch has a default");

        if cases.is_empty() {
            self.push(*value);
            self.e.op(Op::Drop);
            self.e.br(default);

            return;
        }

        let lo = cases.iter().map(|c| c.0).min().unwrap_or(0);
        let hi = cases.iter().map(|c| c.0).max().unwrap_or(0);
        let range = hi.wrapping_sub(lo);
        let dense = range < 4096 && range <= 2 * cases.len() as u64 + 8;

        if dense {
            let n = range as usize + 1;
            let mut table = vec![default; n];
            let mut set = vec![false; n];

            for (k, c) in cases.iter().enumerate() {
                let i = c.0.wrapping_sub(lo) as usize;

                if !set[i] {
                    set[i] = true;
                    table[i] = depths[k];
                }
            }

            self.push_zext(*value);
            self.int_const(w, lo as i64);
            self.e.op(ops.sub);

            if w == WasmTy::I64 {
                // Out-of-range indices must not wrap into the table.
                let t = self.temp(WasmTy::I64);

                self.e.local_tee(t);
                self.e.op(Op::I32WrapI64);
                self.e.i32_const(n as i32);
                self.e.local_get(t);
                self.e.i64_const(n as i64);
                self.e.op(Op::I64LtU);
                self.e.select(WasmTy::I32);
            }

            self.e.br_table(&table, default);

            return;
        }

        let t = self.temp(w);

        self.push_zext(*value);
        self.e.local_set(t);

        for (k, c) in cases.iter().enumerate() {
            self.e.local_get(t);
            self.int_const(w, c.0 as i64);
            self.e.op(ops.eq);
            self.e.br_if(depths[k]);
        }

        self.e.br(default);
    }
}

/// The size and alignment of a scalar in a variadic buffer: integers narrower than `int` as an
/// `int`.
pub(super) fn vararg_cell(ty: Ty, layout: &DataLayout) -> (u64, u64) {
    match ty {
        Ty::I8 | Ty::I16 | Ty::I32 | Ty::F32 => (4, 4),
        Ty::Ptr => (layout.ptr_bytes(), layout.ptr_bytes()),
        _ => (8, 8),
    }
}

/// The signature of `call` as its call site sees it: a variadic callee's declared parameters
/// and the classes of the arguments after them, in `func`.
pub fn call_site_sig(sig: &Sig, call: &jaic::ir::CallInst, func: &Func) -> Sig {
    let mut sig = sig.clone();

    if sig.c_varargs && call.args.len() > sig.params.len() {
        for &a in &call.args[sig.params.len()..] {
            sig.params.push(func.vals[a.0 as usize]);
        }

        if let Some(c) = &mut sig.c_abi {
            c.params.resize(sig.params.len(), None);
        }
    }

    sig
}

pub(super) fn piece_ty(ty: PieceTy) -> WasmTy {
    match ty {
        PieceTy::F32 => WasmTy::F32,
        PieceTy::F64 => WasmTy::F64,
        PieceTy::Int(n) if n <= 4 => WasmTy::I32,
        PieceTy::I64 | PieceTy::Int(_) => WasmTy::I64,
        PieceTy::V2F32 | PieceTy::X87 | PieceTy::F128 => {
            unreachable!("no wasm aggregate travels as {ty:?}")
        }
    }
}

pub(super) fn piece_load(ty: PieceTy) -> Mem {
    match ty {
        PieceTy::F32 => Mem::F32Load,
        PieceTy::F64 => Mem::F64Load,
        PieceTy::Int(1) => Mem::I32Load8U,
        PieceTy::Int(2) => Mem::I32Load16U,
        PieceTy::Int(4) => Mem::I32Load,
        _ => Mem::I64Load,
    }
}

pub(super) fn piece_store(ty: PieceTy) -> Mem {
    match ty {
        PieceTy::F32 => Mem::F32Store,
        PieceTy::F64 => Mem::F64Store,
        PieceTy::Int(1) => Mem::I32Store8,
        PieceTy::Int(2) => Mem::I32Store16,
        PieceTy::Int(4) => Mem::I32Store,
        _ => Mem::I64Store,
    }
}
