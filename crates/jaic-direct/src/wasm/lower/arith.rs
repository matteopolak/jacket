//! Integer and float arithmetic, compares and conversions.
use jaic::ir::{BinOp, CheckReason, CmpOp, ConvOp, Inst, Ty, Val};
use jaic_object::WasmTy;

use super::{Lower, narrow};
use crate::wasm::emit::{Emit, Op};
use crate::wasm::select::{self, int_ops};


impl<E: Emit> Lower<'_, '_, E> {
    pub(super) fn cmp(&mut self, op: CmpOp, ty: Ty, a: Val, b: Val) {
        let w = self.sh.wty(ty);

        if ty.is_float() {
            self.push(a);
            self.push(b);
            self.e.op(select::cmp(op, w));

            return;
        }

        let signed = matches!(op, CmpOp::SLt | CmpOp::SLe | CmpOp::SGt | CmpOp::SGe);

        if signed {
            self.push_sext(a);
            self.push_sext(b);
        } else {
            self.push_zext(a);
            self.push_zext(b);
        }

        self.e.op(select::cmp(op, w));
    }

    pub(super) fn bin(&mut self, op: BinOp, ty: Ty, a: Val, b: Val) {
        if ty.is_float() {
            let o = select::bin(op, self.sh.wty(ty));

            self.push(a);
            self.push(b);
            self.e.op(o);

            return;
        }

        let ops = int_ops(self.sh.wty(ty));
        let w = ops.ty;

        if matches!(op, BinOp::UDiv | BinOp::SDiv | BinOp::URem | BinOp::SRem) {
            self.check_divisor(b, ty);
        }

        match op {
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::And | BinOp::Or | BinOp::Xor => {
                self.push(a);
                self.push(b);
                self.e.op(select::bin(op, w));
            }
            BinOp::UDiv | BinOp::URem => {
                self.push_zext(a);
                self.push_zext(b);
                self.e.op(if op == BinOp::UDiv {
                    ops.div_u
                } else {
                    ops.rem_u
                });
            }
            BinOp::SRem => {
                self.push_sext(a);
                self.push_sext(b);
                self.e.op(ops.rem_s);
            }
            BinOp::SDiv if narrow(ty) => {
                // `MIN / -1` of a narrow type fits an `i32`, and wraps when it is narrowed.
                self.push_sext(a);
                self.push_sext(b);
                self.e.op(ops.div_s);
            }
            BinOp::SDiv => {
                // `MIN / -1` traps in wasm; the IR's answer is `MIN`, which is `0 - a`.
                let (ta, tb) = (self.in_local(a), self.in_local(b));

                self.e.local_get(tb);
                self.int_const(w, -1);
                self.e.op(ops.eq);
                self.e.if_(Some(w));
                self.int_const(w, 0);
                self.e.local_get(ta);
                self.e.op(ops.sub);
                self.e.else_();
                self.e.local_get(ta);
                self.e.local_get(tb);
                self.e.op(ops.div_s);
                self.e.end();
            }
            BinOp::Shl | BinOp::LShr => {
                // A shift by the width or more gives 0.
                let shift = if op == BinOp::Shl {
                    ops.shl
                } else {
                    ops.shr_u
                };

                if let Some(amount) = self.constant_bits(b, ty) {
                    if amount >= u64::from(ops.bits) {
                        self.int_const(w, 0);
                    } else {
                        if op == BinOp::Shl {
                            self.push(a);
                        } else {
                            self.push_zext(a);
                        }

                        self.int_const(w, amount as i64);
                        self.e.op(shift);
                    }

                    return;
                }

                let tb = self.amount(b, ty);

                if op == BinOp::Shl {
                    self.push(a);
                } else {
                    self.push_zext(a);
                }

                self.e.local_get(tb);
                self.e.op(shift);
                self.int_const(w, 0);
                self.e.local_get(tb);
                self.int_const(w, i64::from(ops.bits));
                self.e.op(ops.lt_u);
                self.e.select(w);
            }
            BinOp::AShr => {
                // A shift by the width or more fills with the sign.
                if let Some(amount) = self.constant_bits(b, ty) {
                    self.push_sext(a);
                    self.int_const(w, amount.min(u64::from(ops.bits - 1)) as i64);
                    self.e.op(ops.shr_s);

                    return;
                }

                let tb = self.amount(b, ty);

                self.push_sext(a);
                self.e.local_get(tb);
                self.int_const(w, i64::from(ops.bits - 1));
                self.e.local_get(tb);
                self.int_const(w, i64::from(ops.bits));
                self.e.op(ops.lt_u);
                self.e.select(w);
                self.e.op(ops.shr_s);
            }
            BinOp::Rotl | BinOp::Rotr if !narrow(ty) => {
                self.push(a);
                self.push(b);
                self.e.op(if op == BinOp::Rotl {
                    ops.rotl
                } else {
                    ops.rotr
                });
            }
            BinOp::Rotl | BinOp::Rotr => {
                let bits = if ty == Ty::I8 {
                    8
                } else {
                    16
                };
                let k = self.temp(WasmTy::I32);
                let x = self.temp(WasmTy::I32);

                self.push(b);
                self.e.i32_const(bits - 1);
                self.e.op(Op::I32And);
                self.e.local_set(k);
                self.push_zext(a);
                self.e.local_set(x);

                let (first, second) = if op == BinOp::Rotl {
                    (Op::I32Shl, Op::I32ShrU)
                } else {
                    (Op::I32ShrU, Op::I32Shl)
                };

                self.e.local_get(x);
                self.e.local_get(k);
                self.e.op(first);
                self.e.local_get(x);
                self.e.i32_const(bits);
                self.e.local_get(k);
                self.e.op(Op::I32Sub);
                self.e.op(second);
                self.e.op(Op::I32Or);
            }
            _ => unreachable!("a float operation of an integer"),
        }
    }

    /// Reports a zero divisor and stops, as the other code generators do; wasm's own trap
    /// says nothing of the source. A constant other than zero needs no check.
    fn check_divisor(&mut self, b: Val, ty: Ty) {
        if self.constant_bits(b, ty).is_some_and(|c| c != 0) {
            return;
        }

        self.push_zext(b);
        self.int_const(int_ops(self.sh.wty(ty)).ty, 0);
        self.e.op(int_ops(self.sh.wty(ty)).eq);
        self.e.if_(None);
        self.report(
            CheckReason::DivideByZero as u64,
            &|l| l.e.i64_const(0),
            &|l| l.e.i64_const(0),
            Some(1),
        );
        self.e.op(Op::Unreachable);
        self.e.end();
    }

    /// `b` of type `ty`, zero-extended from its width, when it is a constant.
    fn constant_bits(&self, b: Val, ty: Ty) -> Option<u64> {
        let Some(&Inst::IConst {
            value, ..
        }) = self.def_inst(b)
        else {
            return None;
        };

        Some(match ty {
            Ty::I8 => value & 0xff,
            Ty::I16 => value & 0xffff,
            Ty::I32 => value & 0xffff_ffff,
            _ => value,
        })
    }

    /// A shift amount of type `ty` in a local, zero-extended from its width.
    pub(super) fn amount(&mut self, b: Val, ty: Ty) -> u32 {
        if !narrow(ty) {
            return self.in_local(b);
        }

        let t = self.temp(WasmTy::I32);

        self.push_zext(b);
        self.e.local_set(t);
        t
    }

    pub(super) fn conv(&mut self, op: ConvOp, from: Ty, to: Ty, src: Val) {
        let (wf, wt) = (self.sh.wty(from), self.sh.wty(to));

        match op {
            ConvOp::Trunc | ConvOp::Bitcast if !from.is_float() && !to.is_float() => {
                self.push(src);

                match (wf, wt) {
                    (WasmTy::I64, WasmTy::I32) => self.e.op(Op::I32WrapI64),
                    (WasmTy::I32, WasmTy::I64) => self.e.op(Op::I64ExtendI32U),
                    _ => {}
                }
            }
            ConvOp::Bitcast => {
                self.push(src);

                match (wf, wt) {
                    (WasmTy::F32, WasmTy::I32) => self.e.op(Op::I32ReinterpretF32),
                    (WasmTy::I32, WasmTy::F32) => self.e.op(Op::F32ReinterpretI32),
                    (WasmTy::F64, WasmTy::I64) => self.e.op(Op::I64ReinterpretF64),
                    (WasmTy::I64, WasmTy::F64) => self.e.op(Op::F64ReinterpretI64),
                    (WasmTy::F32, WasmTy::I64) => {
                        self.e.op(Op::I32ReinterpretF32);
                        self.e.op(Op::I64ExtendI32U);
                    }
                    (WasmTy::F64, WasmTy::I32) => {
                        self.e.op(Op::I64ReinterpretF64);
                        self.e.op(Op::I32WrapI64);
                    }
                    (WasmTy::I64, WasmTy::F32) => {
                        self.e.op(Op::I32WrapI64);
                        self.e.op(Op::F32ReinterpretI32);
                    }
                    (WasmTy::I32, WasmTy::F64) => {
                        self.e.op(Op::I64ExtendI32U);
                        self.e.op(Op::F64ReinterpretI64);
                    }
                    _ => {}
                }
            }
            ConvOp::Trunc => self.push(src),
            ConvOp::ZExt => {
                self.push_zext(src);

                if wf == WasmTy::I32 && wt == WasmTy::I64 {
                    self.e.op(Op::I64ExtendI32U);
                }
            }
            ConvOp::SExt => {
                self.push_sext(src);

                if wf == WasmTy::I32 && wt == WasmTy::I64 {
                    self.e.op(Op::I64ExtendI32S);
                }
            }
            ConvOp::FExt => {
                self.push(src);
                self.e.op(Op::F64PromoteF32);
            }
            ConvOp::FTrunc => {
                self.push(src);
                self.e.op(Op::F32DemoteF64);
            }
            ConvOp::SToF | ConvOp::UToF => {
                let signed = op == ConvOp::SToF;

                if signed {
                    self.push_sext(src);
                } else {
                    self.push_zext(src);
                }

                self.e.op(select::int_to_float(wf, wt, signed));
            }
            ConvOp::FToS | ConvOp::FToU => {
                let signed = op == ConvOp::FToS;

                self.push(src);
                self.e.op(select::float_to_int(wf, wt, signed));

                if narrow(to) {
                    // Saturate to the narrow range too.
                    let bits = if to == Ty::I8 {
                        8
                    } else {
                        16
                    };
                    let t = self.temp(WasmTy::I32);

                    self.e.local_set(t);

                    if signed {
                        let (lo, hi) = (-(1i32 << (bits - 1)), (1i32 << (bits - 1)) - 1);

                        self.e.i32_const(hi);
                        self.e.local_get(t);
                        self.e.local_get(t);
                        self.e.i32_const(hi);
                        self.e.op(Op::I32GtS);
                        self.e.select(WasmTy::I32);
                        self.e.local_tee(t);
                        self.e.i32_const(lo);
                        self.e.local_get(t);
                        self.e.i32_const(lo);
                        self.e.op(Op::I32GeS);
                        self.e.select(WasmTy::I32);
                    } else {
                        let hi = (1i32 << bits) - 1;

                        self.e.i32_const(hi);
                        self.e.local_get(t);
                        self.e.local_get(t);
                        self.e.i32_const(hi);
                        self.e.op(Op::I32GtU);
                        self.e.select(WasmTy::I32);
                    }
                }
            }
        }
    }
}
