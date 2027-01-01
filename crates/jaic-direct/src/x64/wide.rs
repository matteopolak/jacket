//! `s128` and `u128` operations that `ir::legalize_func` leaves (`Intrinsic::WideInt`), on
//! values in memory: multiplication and shifts inline, division, remainder and float
//! conversions through the routines of the C compiler's runtime library (`__divti3`, ...), which
//! take and return a 128-bit integer in two general registers.
use jaic::ir::{Val, WideIntArith as Arith, WideIntOp};
use jaic_asm::Prec;
use jaic_asm::x64::{Alu, Cond, Emit, Gpr, Mem, Shift, Size, UnaryOp, Xmm};

use super::lower::X64Lower;
use crate::func::cx::FuncCx;
use crate::reg::{PReg, RegSet};
use crate::symbols::Helper;

const RAX: PReg = PReg::int(0);
const RCX: PReg = PReg::int(1);
const RDX: PReg = PReg::int(2);
const R11: PReg = PReg::int(11);

impl<E: Emit> X64Lower<'_, E> {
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
            WideIntOp::Overflows(Arith::Mul) => {
                self.wide_mul_overflows(cx, signed, args, results[0]);
            }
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

                self.wide_routine(cx, helper, args, |s, cx| {
                    for (k, regs) in [(1, [Gpr::RDI, Gpr::RSI]), (2, [Gpr::RDX, Gpr::RCX])] {
                        cx.copy_to(s, args[k], R11);
                        s.e.mov_rm(Size::B8, regs[0], &Mem::base(Gpr::R11, 0));
                        s.e.mov_rm(Size::B8, regs[1], &Mem::base(Gpr::R11, 8));
                    }
                });
            }
            WideIntOp::FromF64 | WideIntOp::FromF32 => self.float_to_wide(cx, op, signed, args),
            WideIntOp::ToF64 | WideIntOp::ToF32 => {
                let helper = match (op, signed) {
                    (WideIntOp::ToF64, true) => Helper::Floattidf,
                    (WideIntOp::ToF64, false) => Helper::Floatuntidf,
                    (_, true) => Helper::Floattisf,
                    _ => Helper::Floatuntisf,
                };
                let clobbers = self
                    .env()
                    .plan(&super::intrinsics::c_sig(&[], &[]))
                    .clobbers;

                cx.clobber(self, clobbers);
                cx.copy_to(self, args[0], R11);
                self.e.mov_rm(Size::B8, Gpr::RDI, &Mem::base(Gpr::R11, 0));
                self.e.mov_rm(Size::B8, Gpr::RSI, &Mem::base(Gpr::R11, 8));
                self.e
                    .call_sym(self.env().symbols.helper(helper), self.call_kind());
                cx.def_in(self, results[0], PReg::float(0));
            }
            _ => unreachable!("`check::scan` refuses WideInt({op:?})"),
        }
    }

    /// Calls `helper` with the arguments `load` puts in place, and stores its 128-bit result
    /// (`rdx:rax`) at the address `args[0]`, kept on the stack across the call.
    fn wide_routine(
        &mut self,
        cx: &mut FuncCx<'_>,
        helper: Helper,
        args: &[Val],
        load: impl FnOnce(&mut Self, &mut FuncCx<'_>),
    ) {
        let clobbers = self
            .env()
            .plan(&super::intrinsics::c_sig(&[], &[]))
            .clobbers;

        cx.clobber(self, clobbers);
        cx.copy_to(self, args[0], R11);
        // Twice: the stack stays aligned for the call.
        self.e.push(Gpr::R11);
        self.e.push(Gpr::R11);
        load(self, cx);
        self.e
            .call_sym(self.env().symbols.helper(helper), self.call_kind());
        self.e.pop(Gpr::R11);
        self.e.pop(Gpr::R11);
        self.e.mov_mr(Size::B8, &Mem::base(Gpr::R11, 0), Gpr::RAX);
        self.e.mov_mr(Size::B8, &Mem::base(Gpr::R11, 8), Gpr::RDX);
    }

    /// `(dst, x)`: `x` toward zero, saturating, NaN giving 0. The routine converts the values in
    /// range; the others never reach it.
    fn float_to_wide(&mut self, cx: &mut FuncCx<'_>, op: WideIntOp, signed: bool, args: &[Val]) {
        let clobbers = self
            .env()
            .plan(&super::intrinsics::c_sig(&[], &[]))
            .clobbers;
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
        let (nan, above, below, store) = (
            self.e.label(),
            self.e.label(),
            self.e.label(),
            self.e.label(),
        );

        cx.clobber(self, clobbers);
        cx.copy_to(self, args[0], R11);
        self.e.push(Gpr::R11);
        self.e.push(Gpr::R11);
        cx.copy_to(self, args[1], self.regs.scratch[1]);

        if op == WideIntOp::FromF32 {
            self.e.cvt_f_to_f(Prec::F32, Xmm(0), self.xs);
        } else {
            self.e.fmov_rr(Prec::F64, Xmm(0), self.xs);
        }

        self.e.fcmp(Prec::F64, Xmm(0), Xmm(0));
        self.e.jcc(Cond::P, nan);
        self.e.mov_ri(Size::B8, Gpr::R11, up.to_bits() as i64);
        self.e.fbits_from_gpr(Prec::F64, self.xs, Gpr::R11);
        self.e.fcmp(Prec::F64, Xmm(0), self.xs);
        self.e.jcc(Cond::Ae, above);
        self.e.mov_ri(Size::B8, Gpr::R11, down.to_bits() as i64);
        self.e.fbits_from_gpr(Prec::F64, self.xs, Gpr::R11);
        self.e.fcmp(Prec::F64, self.xs, Xmm(0));
        self.e.jcc(Cond::Ae, below);
        self.e
            .call_sym(self.env().symbols.helper(helper), self.call_kind());
        self.e.jmp(store);

        for (label, (lo, hi)) in [(nan, (0, 0)), (above, max), (below, min)] {
            self.e.bind(label);
            self.e.mov_ri(Size::B8, Gpr::RAX, lo as i64);
            self.e.mov_ri(Size::B8, Gpr::RDX, hi as i64);
            self.e.jmp(store);
        }

        self.e.bind(store);
        self.e.pop(Gpr::R11);
        self.e.pop(Gpr::R11);
        self.e.mov_mr(Size::B8, &Mem::base(Gpr::R11, 0), Gpr::RAX);
        self.e.mov_mr(Size::B8, &Mem::base(Gpr::R11, 8), Gpr::RDX);
    }

    /// `(a, b) -> I8`: whether the product overflows the type. The magnitudes' unsigned product
    /// must fit 128 bits, and for `s128` stay below 2^127 (or at most 2^127 when the product is
    /// negative).
    fn wide_mul_overflows(&mut self, cx: &mut FuncCx<'_>, signed: bool, args: &[Val], result: Val) {
        let (r8, r9, r10) = (PReg::int(8), PReg::int(9), PReg::int(10));
        let area = cx.frame_area(32, 16);
        let m = |at: i32| Mem::base(Gpr::RBP, area.disp + at);

        cx.clobber(self, RegSet::of(&[RAX, RCX, RDX, r8, r9, r10]));
        cx.def_in(self, result, r10);
        self.operands(cx, &[(args[0], Gpr::RSI), (args[1], Gpr::RDI)]);

        // The magnitudes, and in r9 whether exactly one operand is negative.
        self.e.alu_rr(Alu::Xor, Size::B4, Gpr::R9, Gpr::R9);

        for (src, at) in [(Gpr::RSI, 0), (Gpr::RDI, 16)] {
            let done = self.e.label();

            self.e.mov_rm(Size::B8, Gpr::RAX, &Mem::base(src, 0));
            self.e.mov_rm(Size::B8, Gpr::RDX, &Mem::base(src, 8));

            if signed {
                self.e.test_rr(Size::B8, Gpr::RDX, Gpr::RDX);
                self.e.jcc(Cond::Ns, done);
                self.e.alu_ri(Alu::Xor, Size::B4, Gpr::R9, 1);
                self.e.unary_r(UnaryOp::Neg, Size::B8, Gpr::RAX);
                self.e.alu_ri(Alu::Adc, Size::B8, Gpr::RDX, 0);
                self.e.unary_r(UnaryOp::Neg, Size::B8, Gpr::RDX);
                self.e.bind(done);
            }

            self.e.mov_mr(Size::B8, &m(at), Gpr::RAX);
            self.e.mov_mr(Size::B8, &m(at + 8), Gpr::RDX);
        }

        // Unsigned: both high halves set, a cross product past 64 bits, or a carry out of the
        // high half. r8 ends as the high half of the product, rax the low.
        let (over, done, skip) = (self.e.label(), self.e.label(), self.e.label());
        let flag = |s: &mut Self| {
            s.e.setcc(Cond::B, Gpr::R11);
            s.e.movzx_rr(Size::B1, Gpr::R11, Gpr::R11);
            s.e.alu_rr(Alu::Or, Size::B4, Gpr::R10, Gpr::R11);
        };

        self.e.alu_rr(Alu::Xor, Size::B4, Gpr::R10, Gpr::R10);
        self.e.mov_rm(Size::B8, Gpr::RAX, &m(8));
        self.e.test_rr(Size::B8, Gpr::RAX, Gpr::RAX);
        self.e.jcc(Cond::E, skip);
        self.e.mov_rm(Size::B8, Gpr::RAX, &m(24));
        self.e.test_rr(Size::B8, Gpr::RAX, Gpr::RAX);
        self.e.jcc(Cond::Ne, over);
        self.e.bind(skip);
        self.e.mov_rm(Size::B8, Gpr::RAX, &m(8));
        self.e.mov_rm(Size::B8, Gpr::RCX, &m(16));
        self.e.unary_r(UnaryOp::Mul, Size::B8, Gpr::RCX);
        flag(self);
        self.e.mov_rr(Size::B8, Gpr::R8, Gpr::RAX);
        self.e.mov_rm(Size::B8, Gpr::RAX, &m(0));
        self.e.mov_rm(Size::B8, Gpr::RCX, &m(24));
        self.e.unary_r(UnaryOp::Mul, Size::B8, Gpr::RCX);
        flag(self);
        self.e.alu_rr(Alu::Add, Size::B8, Gpr::R8, Gpr::RAX);
        flag(self);
        self.e.mov_rm(Size::B8, Gpr::RAX, &m(0));
        self.e.mov_rm(Size::B8, Gpr::RCX, &m(16));
        self.e.unary_r(UnaryOp::Mul, Size::B8, Gpr::RCX);
        self.e.alu_rr(Alu::Add, Size::B8, Gpr::R8, Gpr::RDX);
        flag(self);

        if signed {
            let negative = self.e.label();

            self.e.test_rr(Size::B4, Gpr::R10, Gpr::R10);
            self.e.jcc(Cond::Ne, done);
            self.e.test_rr(Size::B4, Gpr::R9, Gpr::R9);
            self.e.jcc(Cond::Ne, negative);
            // Positive: at least 2^127 overflows.
            self.e.test_rr(Size::B8, Gpr::R8, Gpr::R8);
            self.e.jcc(Cond::S, over);
            self.e.jmp(done);
            // Negative: more than 2^127 overflows.
            self.e.bind(negative);
            self.e.mov_ri(Size::B8, Gpr::R11, i64::MIN);
            self.e.alu_rr(Alu::Cmp, Size::B8, Gpr::R8, Gpr::R11);
            self.e.jcc(Cond::A, over);
            self.e.jcc(Cond::Ne, done);
            self.e.test_rr(Size::B8, Gpr::RAX, Gpr::RAX);
            self.e.jcc(Cond::Ne, over);
        }

        self.e.jmp(done);
        self.e.bind(over);
        self.e.mov_ri(Size::B4, Gpr::R10, 1);
        self.e.bind(done);
        self.restore_rsi_rdi();
    }

    /// `(dst, a, b)`: the product modulo 2^128.
    fn wide_mul(&mut self, cx: &mut FuncCx<'_>, args: &[Val]) {
        cx.clobber(self, RegSet::of(&[RAX, RCX, RDX, PReg::int(8)]));
        self.operands(
            cx,
            &[(args[0], Gpr::R8), (args[1], Gpr::RSI), (args[2], Gpr::RDI)],
        );

        let (a, b) = (Gpr::RSI, Gpr::RDI);
        let at = Mem::base;

        self.e.mov_rm(Size::B8, Gpr::RAX, &at(a, 0));
        self.e.mov_rm(Size::B8, Gpr::RCX, &at(b, 0));
        self.e.unary_r(UnaryOp::Mul, Size::B8, Gpr::RCX);
        self.e.mov_rm(Size::B8, Gpr::R11, &at(a, 0));
        self.e.mov_rm(Size::B8, Gpr::RCX, &at(b, 8));
        self.e.imul_rr(Size::B8, Gpr::RCX, Gpr::R11);
        self.e.alu_rr(Alu::Add, Size::B8, Gpr::RDX, Gpr::RCX);
        self.e.mov_rm(Size::B8, Gpr::RCX, &at(a, 8));
        self.e.mov_rm(Size::B8, Gpr::R11, &at(b, 0));
        self.e.imul_rr(Size::B8, Gpr::RCX, Gpr::R11);
        self.e.alu_rr(Alu::Add, Size::B8, Gpr::RDX, Gpr::RCX);
        self.e.mov_mr(Size::B8, &at(Gpr::R8, 0), Gpr::RAX);
        self.e.mov_mr(Size::B8, &at(Gpr::R8, 8), Gpr::RDX);
        self.restore_rsi_rdi();
    }

    /// `(dst, a, amount)`: a shift by 128 or more gives 0, or the sign for a signed right shift.
    fn wide_shift(&mut self, cx: &mut FuncCx<'_>, left: bool, signed: bool, args: &[Val]) {
        cx.clobber(self, RegSet::of(&[RAX, RCX, RDX]));
        self.operands(
            cx,
            &[
                (args[0], Gpr::RDI),
                (args[1], Gpr::RSI),
                (args[2], Gpr::RCX),
            ],
        );

        let (lo, hi) = (Gpr::RAX, Gpr::RDX);
        let (big, mid, store) = (self.e.label(), self.e.label(), self.e.label());
        let right = if signed {
            Shift::Sar
        } else {
            Shift::Shr
        };

        self.e.mov_rm(Size::B8, lo, &Mem::base(Gpr::RSI, 0));
        self.e.mov_rm(Size::B8, hi, &Mem::base(Gpr::RSI, 8));
        self.e.alu_ri(Alu::Cmp, Size::B8, Gpr::RCX, 127);
        self.e.jcc(Cond::A, big);
        self.e.alu_ri(Alu::Cmp, Size::B8, Gpr::RCX, 63);
        self.e.jcc(Cond::A, mid);
        self.e.test_rr(Size::B1, Gpr::RCX, Gpr::RCX);
        self.e.jcc(Cond::E, store);

        // 1 to 63: the bits that cross the halves go through r11.
        if left {
            self.e.mov_rr(Size::B8, Gpr::R11, lo);
            self.e.shift_cl(Shift::Shl, Size::B8, hi);
            self.e.shift_cl(Shift::Shl, Size::B8, lo);
            self.e.unary_r(UnaryOp::Neg, Size::B8, Gpr::RCX);
            self.e.shift_cl(Shift::Shr, Size::B8, Gpr::R11);
            self.e.alu_rr(Alu::Or, Size::B8, hi, Gpr::R11);
        } else {
            self.e.mov_rr(Size::B8, Gpr::R11, hi);
            self.e.shift_cl(Shift::Shr, Size::B8, lo);
            self.e.shift_cl(right, Size::B8, hi);
            self.e.unary_r(UnaryOp::Neg, Size::B8, Gpr::RCX);
            self.e.shift_cl(Shift::Shl, Size::B8, Gpr::R11);
            self.e.alu_rr(Alu::Or, Size::B8, lo, Gpr::R11);
        }

        self.e.jmp(store);

        // 64 to 127: one half moves to the other.
        self.e.bind(mid);

        if left {
            self.e.mov_rr(Size::B8, hi, lo);
            self.e.shift_cl(Shift::Shl, Size::B8, hi);
            self.e.alu_rr(Alu::Xor, Size::B4, lo, lo);
        } else {
            self.e.mov_rr(Size::B8, lo, hi);
            self.e.shift_cl(right, Size::B8, lo);
            self.fill_high(signed, hi);
        }

        self.e.jmp(store);

        // 128 and more.
        self.e.bind(big);

        if left || !signed {
            self.e.alu_rr(Alu::Xor, Size::B4, lo, lo);
            self.e.alu_rr(Alu::Xor, Size::B4, hi, hi);
        } else {
            self.e.shift_ri(Shift::Sar, Size::B8, hi, 63);
            self.e.mov_rr(Size::B8, lo, hi);
        }

        self.e.bind(store);
        self.e.mov_mr(Size::B8, &Mem::base(Gpr::RDI, 0), lo);
        self.e.mov_mr(Size::B8, &Mem::base(Gpr::RDI, 8), hi);
        self.restore_rsi_rdi();
    }

    /// Saves rsi and rdi (callee-saved on Windows, and never allocated there), then puts each
    /// value in its register. Every value is read (through r11, onto the stack) before any of
    /// those registers is written: the allocator may hold a later operand in rsi or rdi.
    /// Only rsi and rdi stay pushed.
    fn operands(&mut self, cx: &mut FuncCx<'_>, values: &[(Val, Gpr)]) {
        self.e.push(Gpr::RSI);
        self.e.push(Gpr::RDI);

        for &(v, _) in values {
            cx.copy_to(self, v, R11);
            self.e.push(Gpr::R11);
        }

        let n = values.len() as i32;

        for (k, &(_, r)) in values.iter().enumerate() {
            self.e
                .mov_rm(Size::B8, r, &Mem::base(Gpr::RSP, 8 * (n - 1 - k as i32)));
        }

        self.e.alu_ri(Alu::Add, Size::B8, Gpr::RSP, 8 * n);
    }

    fn restore_rsi_rdi(&mut self) {
        self.e.pop(Gpr::RDI);
        self.e.pop(Gpr::RSI);
    }

    /// The high half after a right shift by 64 or more: the sign, or 0.
    fn fill_high(&mut self, signed: bool, hi: Gpr) {
        if signed {
            self.e.shift_ri(Shift::Sar, Size::B8, hi, 63);
        } else {
            self.e.alu_rr(Alu::Xor, Size::B4, hi, hi);
        }
    }
}
