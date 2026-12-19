//! `s128` and `u128` operations that `ir::legalize_func` leaves (`Intrinsic::WideInt`), on values
//! in memory: multiplication and shifts inline; division, remainder and float conversions
//! through the C compiler's runtime library (`__divti3`, `__udivti3`, `__modti3`, `__umodti3`,
//! `__floattidf`, `__floatuntidf`, `__floattisf`, `__floatuntisf`, `__fixdfti`, `__fixunsdfti`,
//! the routines LLVM and Cranelift call), which take and return a 128-bit integer in two `x`
//! registers (AAPCS64 section 6.8.2, C.9-C.10). Windows has no such library: `refuses` says so.
use jaic::ir::{Val, WideIntArith as Arith, WideIntOp};
use jaic_asm::Prec;
use jaic_asm::a64::{AddSub, Cond, Emit, Gpr, Mem, ShiftOp, Size};

use super::lower::{A64Lower, F0, S0, S1, call_clobbers, gpr};
use crate::abi::PieceTy;
use crate::func::cx::{Addr, FuncCx};
use crate::func::lower::TargetLower;
use crate::reg::{PReg, RegClass};
use crate::symbols::Helper;

/// Why arm64 cannot compile `op`, if it cannot.
pub(super) fn refuses(op: WideIntOp, windows: bool) -> Option<&'static str> {
    match op {
        WideIntOp::Arith(Arith::Div | Arith::Rem)
        | WideIntOp::FromF64
        | WideIntOp::FromF32
        | WideIntOp::ToF64
        | WideIntOp::ToF32
            if windows =>
        {
            Some("128-bit division and float conversions on Windows (no `__divti3` there)")
        }
        _ => None,
    }
}

impl<E: Emit> A64Lower<'_, E> {
    pub(super) fn wide_int(
        &mut self,
        cx: &mut FuncCx<'_>,
        op: WideIntOp,
        signed: bool,
        args: &[Val],
        results: &[Val],
    ) {
        match op {
            WideIntOp::Arith(Arith::Mul) => self.wide_mul(cx, args),
            WideIntOp::Shl | WideIntOp::Shr => {
                self.wide_shift(cx, op == WideIntOp::Shl, signed, args);
            }
            WideIntOp::Arith(Arith::Div | Arith::Rem) => {
                let helper = match (op, signed) {
                    (WideIntOp::Arith(Arith::Div), true) => Helper::Divti3,
                    (WideIntOp::Arith(Arith::Div), false) => Helper::Udivti3,
                    (_, true) => Helper::Modti3,
                    _ => Helper::Umodti3,
                };
                let slot = self.keep_dst(cx, args[0]);

                for (k, lo) in [(1, Gpr(0)), (2, Gpr(2))] {
                    cx.copy_to(self, args[k], PReg::int(S0.0));
                    self.e.ldp(Size::X, lo, Gpr(lo.0 + 1), &Mem::offset(S0, 0));
                }

                let sym = self.helper(helper);

                self.e.bl_sym(sym);
                self.store_result(&slot);
            }
            WideIntOp::ToF64 | WideIntOp::ToF32 => {
                let helper = match (op, signed) {
                    (WideIntOp::ToF64, true) => Helper::Floattidf,
                    (WideIntOp::ToF64, false) => Helper::Floatuntidf,
                    (_, true) => Helper::Floattisf,
                    _ => Helper::Floatuntisf,
                };

                cx.clobber(self, call_clobbers());
                cx.copy_to(self, args[0], PReg::int(S0.0));
                self.e.ldp(Size::X, Gpr(0), Gpr(1), &Mem::offset(S0, 0));

                let sym = self.helper(helper);

                self.e.bl_sym(sym);
                cx.def_in(self, results[0], PReg::float(0));
            }
            WideIntOp::FromF64 | WideIntOp::FromF32 => self.float_to_wide(cx, op, signed, args),
            WideIntOp::Overflows(Arith::Mul) => self.wide_mul_overflows(cx, signed, args, results),
            _ => unreachable!("`check::scan` refuses WideInt({op:?})"),
        }
    }

    /// Frees the call-clobbered registers and keeps the destination address `dst` in a frame
    /// slot across a routine call.
    fn keep_dst(&mut self, cx: &mut FuncCx<'_>, dst: Val) -> Addr {
        let slot = cx.frame_area(8, 8);
        let d = cx.use_reg(self, dst);

        self.store_piece(PieceTy::I64, &slot, d);
        cx.clobber(self, call_clobbers());
        slot
    }

    /// Stores the 128-bit result in `x0:x1` at the address kept in `slot`.
    fn store_result(&mut self, slot: &Addr) {
        self.load_piece(PieceTy::I64, PReg::int(S0.0), slot);
        self.e.stp(Size::X, Gpr(0), Gpr(1), &Mem::offset(S0, 0));
    }

    /// `(dst, x)`: `x` toward zero, saturating, NaN giving 0. The routine converts the values in
    /// range; the others never reach it.
    fn float_to_wide(&mut self, cx: &mut FuncCx<'_>, op: WideIntOp, signed: bool, args: &[Val]) {
        let (helper, down, up, min, max) = if signed {
            (
                Helper::Fixdfti,
                -(2f64.powi(127)),
                2f64.powi(127),
                (0, 1u64 << 63),
                (u64::MAX, u64::MAX >> 1),
            )
        } else {
            (
                Helper::Fixunsdfti,
                -1.0,
                2f64.powi(128),
                (0, 0),
                (u64::MAX, u64::MAX),
            )
        };
        let slot = self.keep_dst(cx, args[0]);
        let (nan, above, below, store) = (
            self.e.label(),
            self.e.label(),
            self.e.label(),
            self.e.label(),
        );
        let d0 = jaic_asm::a64::Fpr(0);

        cx.copy_to(self, args[1], PReg::float(F0.0));

        if op == WideIntOp::FromF32 {
            self.e.fcvt(Prec::F32, d0, F0);
        } else {
            self.e.fmov_rr(Prec::F64, d0, F0);
        }

        self.e.fcmp(Prec::F64, d0, d0);
        self.e.b_cond(Cond::Vs, nan);
        self.e.mov_imm(Size::X, S1, up.to_bits());
        self.e.fmov_from_gpr(Prec::F64, F0, S1);
        self.e.fcmp(Prec::F64, d0, F0);
        self.e.b_cond(Cond::Ge, above);
        self.e.mov_imm(Size::X, S1, down.to_bits());
        self.e.fmov_from_gpr(Prec::F64, F0, S1);
        self.e.fcmp(Prec::F64, F0, d0);
        self.e.b_cond(Cond::Ge, below);

        let sym = self.helper(helper);

        self.e.bl_sym(sym);
        self.e.b(store);

        for (label, (lo, hi)) in [(nan, (0, 0)), (above, max), (below, min)] {
            self.e.bind(label);
            self.e.mov_imm(Size::X, Gpr(0), lo);
            self.e.mov_imm(Size::X, Gpr(1), hi);
            self.e.b(store);
        }

        self.e.bind(store);
        self.store_result(&slot);
    }

    /// `(dst, a, b)`: the product modulo 2^128.
    fn wide_mul(&mut self, cx: &mut FuncCx<'_>, args: &[Val]) {
        let d = gpr(cx.use_reg(self, args[0]));
        let a = gpr(cx.use_reg(self, args[1]));
        let b = gpr(cx.use_reg(self, args[2]));
        let (b0, b1, hi) = (
            gpr(cx.temp(self, RegClass::Int)),
            gpr(cx.temp(self, RegClass::Int)),
            gpr(cx.temp(self, RegClass::Int)),
        );

        self.e.ldp(Size::X, S0, S1, &Mem::offset(a, 0));
        self.e.ldp(Size::X, b0, b1, &Mem::offset(b, 0));
        // hi = umulh(a0, b0) + a0 * b1 + a1 * b0; lo = a0 * b0
        self.e.umulh(hi, S0, b0);
        self.e.madd(Size::X, hi, S0, b1, hi);
        self.e.madd(Size::X, hi, S1, b0, hi);
        self.e.madd(Size::X, S1, S0, b0, Gpr::ZR);
        self.e.stp(Size::X, S1, hi, &Mem::offset(d, 0));
    }

    /// `(a, b) -> I8`: whether the 128-bit product overflows. Unsigned: both high halves
    /// nonzero, a cross product with a nonzero high half, or a carry out of the middle sum.
    /// Signed: the same on the magnitudes, or the product's bit 127 set unless it is exactly
    /// 2^127 and negative.
    fn wide_mul_overflows(
        &mut self,
        cx: &mut FuncCx<'_>,
        signed: bool,
        args: &[Val],
        results: &[Val],
    ) {
        let pa = gpr(cx.use_reg(self, args[0]));
        let pb = gpr(cx.use_reg(self, args[1]));
        let mut temp = || gpr(cx.temp(self, RegClass::Int));
        let (a0, a1, b0, b1, acc, t, h, ng) = (
            temp(),
            temp(),
            temp(),
            temp(),
            temp(),
            temp(),
            temp(),
            temp(),
        );
        let flag = |s: &mut Self, r: Gpr, cond: Cond| {
            s.e.add_sub_ri(AddSub::Sub, true, Size::X, Gpr::ZR, r, 0, false);
            s.e.cset(Size::X, cond, r);
        };

        self.e.ldp(Size::X, a0, a1, &Mem::offset(pa, 0));
        self.e.ldp(Size::X, b0, b1, &Mem::offset(pb, 0));

        if signed {
            self.e
                .logic_rr(jaic_asm::a64::Logic::Eor, Size::X, ng, a1, b1);
            self.e.shift_ri(ShiftOp::Lsr, Size::X, ng, ng, 63);

            for (lo, hi) in [(a0, a1), (b0, b1)] {
                // -x = (0 - lo, ~hi + (lo == 0)), taken when hi < 0.
                self.e
                    .add_sub_rr_lsl(AddSub::Sub, false, Size::X, S0, Gpr::ZR, lo, 0);
                self.e
                    .add_sub_ri(AddSub::Sub, true, Size::X, Gpr::ZR, lo, 0, false);
                self.e.cset(Size::X, Cond::Eq, t);
                self.e
                    .logic_rr(jaic_asm::a64::Logic::Orn, Size::X, S1, Gpr::ZR, hi);
                self.e.add_sub_rr(AddSub::Add, false, Size::X, S1, S1, t);
                self.e
                    .add_sub_ri(AddSub::Sub, true, Size::X, Gpr::ZR, hi, 0, false);
                self.e.csel(Size::X, Cond::Lt, lo, S0, lo);
                self.e.csel(Size::X, Cond::Lt, hi, S1, hi);
            }
        }

        // acc = a1 != 0 && b1 != 0
        self.e.mov_rr(Size::X, t, a1);
        flag(self, t, Cond::Ne);
        self.e.mov_rr(Size::X, acc, b1);
        flag(self, acc, Cond::Ne);
        self.e
            .logic_rr(jaic_asm::a64::Logic::And, Size::X, acc, acc, t);

        for (x, y) in [(a1, b0), (a0, b1)] {
            self.e.umulh(t, x, y);
            flag(self, t, Cond::Ne);
            self.e
                .logic_rr(jaic_asm::a64::Logic::Orr, Size::X, acc, acc, t);
        }

        // h = umulh(a0, b0) + a1 * b0 + a0 * b1, with the carries.
        self.e.umulh(h, a0, b0);

        for (x, y) in [(a1, b0), (a0, b1)] {
            self.e.madd(Size::X, t, x, y, Gpr::ZR);
            self.e.add_sub_rr(AddSub::Add, true, Size::X, h, h, t);
            self.e.cset(Size::X, Cond::Hs, t);
            self.e
                .logic_rr(jaic_asm::a64::Logic::Orr, Size::X, acc, acc, t);
        }

        if signed {
            // Bit 127, unless the product is exactly 2^127 and negative.
            self.e.shift_ri(ShiftOp::Lsr, Size::X, t, h, 63);
            self.e.madd(Size::X, S0, a0, b0, Gpr::ZR);
            self.e.mov_imm(Size::X, S1, 1 << 63);
            self.e
                .add_sub_rr(AddSub::Sub, true, Size::X, Gpr::ZR, h, S1);
            self.e.cset(Size::X, Cond::Eq, S1);
            flag(self, S0, Cond::Eq);
            self.e
                .logic_rr(jaic_asm::a64::Logic::And, Size::X, S1, S1, S0);
            self.e
                .logic_rr(jaic_asm::a64::Logic::And, Size::X, S1, S1, ng);
            self.e
                .logic_rr(jaic_asm::a64::Logic::Bic, Size::X, t, t, S1);
            self.e
                .logic_rr(jaic_asm::a64::Logic::Orr, Size::X, acc, acc, t);
        }

        let d = gpr(cx.def_reg(self, results[0]));

        self.e.mov_rr(Size::X, d, acc);
    }

    /// `(dst, a, amount)`: a shift by 128 or more gives 0, or the sign for a signed right shift.
    fn wide_shift(&mut self, cx: &mut FuncCx<'_>, left: bool, signed: bool, args: &[Val]) {
        let d = gpr(cx.use_reg(self, args[0]));
        let a = gpr(cx.use_reg(self, args[1]));
        let n = gpr(cx.use_reg(self, args[2]));
        let t = gpr(cx.temp(self, RegClass::Int));
        let (lo, hi) = (S0, S1);
        let (big, mid, store) = (self.e.label(), self.e.label(), self.e.label());
        let right = if signed {
            ShiftOp::Asr
        } else {
            ShiftOp::Lsr
        };

        self.e.ldp(Size::X, lo, hi, &Mem::offset(a, 0));
        self.cmp_const(Size::X, n, 127);
        self.e.b_cond(Cond::Hi, big);
        self.cmp_const(Size::X, n, 63);
        self.e.b_cond(Cond::Hi, mid);
        self.e.cbz(Size::X, n, store);

        // 1 to 63: the bits that cross the halves go through `t`; a register shift takes its
        // amount modulo 64, so `-n` shifts by `64 - n`.
        self.e
            .add_sub_rr_lsl(AddSub::Sub, true, Size::X, t, Gpr::ZR, n, 0);

        if left {
            self.e.shift_rr(ShiftOp::Lsr, Size::X, t, lo, t);
            self.e.shift_rr(ShiftOp::Lsl, Size::X, hi, hi, n);
            self.e.shift_rr(ShiftOp::Lsl, Size::X, lo, lo, n);
            self.e
                .logic_rr(jaic_asm::a64::Logic::Orr, Size::X, hi, hi, t);
        } else {
            self.e.shift_rr(ShiftOp::Lsl, Size::X, t, hi, t);
            self.e.shift_rr(ShiftOp::Lsr, Size::X, lo, lo, n);
            self.e.shift_rr(right, Size::X, hi, hi, n);
            self.e
                .logic_rr(jaic_asm::a64::Logic::Orr, Size::X, lo, lo, t);
        }

        self.e.b(store);

        // 64 to 127: one half moves to the other (the register shift takes `n - 64`).
        self.e.bind(mid);

        if left {
            self.e.shift_rr(ShiftOp::Lsl, Size::X, hi, lo, n);
            self.e.mov_imm(Size::X, lo, 0);
        } else {
            self.e.shift_rr(right, Size::X, lo, hi, n);
            self.fill_high(signed, hi);
        }

        self.e.b(store);

        // 128 and more.
        self.e.bind(big);

        if left || !signed {
            self.e.mov_imm(Size::X, lo, 0);
            self.e.mov_imm(Size::X, hi, 0);
        } else {
            self.e.shift_ri(ShiftOp::Asr, Size::X, hi, hi, 63);
            self.e.mov_rr(Size::X, lo, hi);
        }

        self.e.bind(store);
        self.e.stp(Size::X, lo, hi, &Mem::offset(d, 0));
    }

    /// The high half after a right shift by 64 or more: the sign, or 0.
    fn fill_high(&mut self, signed: bool, hi: Gpr) {
        if signed {
            self.e.shift_ri(ShiftOp::Asr, Size::X, hi, hi, 63);
        } else {
            self.e.mov_imm(Size::X, hi, 0);
        }
    }
}
