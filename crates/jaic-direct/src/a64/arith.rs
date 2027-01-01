//! Integer and float arithmetic, shifts, rotates and compares on arm64.
use jaic::ir::{BinOp, CmpOp, Ty, Val};
use jaic_asm::a64::{AddSubOp, BitmaskOp, Cond, Emit, Gpr, LogicOp, ShiftOp, Size, add_imm_ok};

use super::lower::{
    A64Lower, AddImm, LogicImm, S0, S1, bits, fpr, gpr, masked, prec, signed_cmp, size,
};
use super::select::{self, Bin, Shift};
use crate::func::cx::{FuncCx, Src};
use crate::select::Divide;

impl<E: Emit> A64Lower<'_, E> {
    pub(super) fn bin(&mut self, cx: &mut FuncCx<'_>, dst: Val, op: BinOp, ty: Ty, a: Val, b: Val) {
        let sz = size(ty);

        match select::bin(op) {
            Bin::AddSub(add) => {
                let ra = gpr(cx.use_reg(self, a));
                let sb = self.src(cx, b, &AddImm);
                let d = gpr(cx.def_reg(self, dst));

                match sb {
                    Src::Reg(rb) => self.e.add_sub_rr(add, sz, d, ra, gpr(rb)),
                    Src::Imm(i) => {
                        let (imm, shifted) =
                            add_imm_ok(i.unsigned_abs()).expect("`AddImm` said it fits");
                        let op = if i < 0 {
                            add.negated()
                        } else {
                            add
                        };

                        self.e.add_sub_ri(op, sz, d, ra, imm, shifted);
                    }
                }
            }
            Bin::Logic(register, immediate) => {
                let ra = gpr(cx.use_reg(self, a));
                let sb = self.src(cx, b, &LogicImm(ty));
                let d = gpr(cx.def_reg(self, dst));

                match sb {
                    Src::Reg(rb) => self.e.logic_rr(register, sz, d, ra, gpr(rb)),
                    Src::Imm(i) => {
                        self.e.logic_ri(immediate, sz, d, ra, masked(ty, i as u64));
                    }
                }
            }
            Bin::Mul => {
                let ra = gpr(cx.use_reg(self, a));
                let rb = gpr(cx.use_reg(self, b));
                let d = gpr(cx.def_reg(self, dst));

                self.e.madd(sz, d, ra, rb, Gpr::ZR);
            }
            Bin::Divide(Divide {
                signed,
                rem,
            }) => {
                let ra = gpr(cx.use_reg(self, a));
                let rb = gpr(cx.use_reg(self, b));

                self.extend(ty, signed, S0, ra);
                self.extend(ty, signed, S1, rb);

                self.check_divisor(S1);

                let d = gpr(cx.def_reg(self, dst));

                // 64-bit division of the extended values: `MIN / -1` of a narrow type is
                // `-MIN`, whose low bits are `MIN`, and 64-bit `sdiv` wraps it too.
                if signed {
                    self.e.sdiv(Size::X, d, S0, S1);
                } else {
                    self.e.udiv(Size::X, d, S0, S1);
                }

                if rem {
                    self.e.msub(Size::X, d, d, S1, S0);
                }
            }
            Bin::Shift(shift) => {
                let ra = gpr(cx.use_reg(self, a));
                let rb = gpr(cx.use_reg(self, b));
                let n = bits(ty);

                // The amount is a count of the type's width; a shift by the width or more gives
                // 0, or the sign for `AShr`.
                self.extend(ty, false, S1, rb);

                let op = shift.instruction();

                match shift {
                    Shift::Left => {
                        self.e.shift_rr(op, Size::X, S0, ra, S1);
                    }
                    Shift::Right => {
                        self.extend(ty, false, S0, ra);
                        self.e.shift_rr(op, Size::X, S0, S0, S1);
                    }
                    Shift::Arithmetic => {
                        self.extend(ty, true, S0, ra);
                        self.cmp_const(Size::X, S1, 63);

                        let d = gpr(cx.def_reg(self, dst));

                        self.e.mov_imm(Size::X, d, 63);
                        self.e.csel(Size::X, Cond::Hi, S1, d, S1);
                        self.e.shift_rr(op, Size::X, d, S0, S1);

                        return;
                    }
                }

                self.cmp_const(Size::X, S1, u64::from(n));

                let d = gpr(cx.def_reg(self, dst));

                self.e.csel(Size::X, Cond::Hs, d, Gpr::ZR, S0);
            }
            Bin::Rotate {
                left,
            } => {
                let ra = gpr(cx.use_reg(self, a));
                let rb = gpr(cx.use_reg(self, b));
                let n = bits(ty);

                if n >= 32 {
                    if left {
                        // Rotating left by k is rotating right by -k, modulo the width.
                        self.e
                            .add_sub_rr_lsl(AddSubOp::Subs, sz, S1, Gpr::ZR, rb, 0);
                    } else {
                        self.e.mov_rr(Size::X, S1, rb);
                    }

                    let d = gpr(cx.def_reg(self, dst));

                    self.e.shift_rr(ShiftOp::Ror, sz, d, ra, S1);

                    return;
                }

                // Narrow: k = amount mod width (as a left rotation), then (x << k) | (x >> (n - k)).
                if left {
                    self.e
                        .logic_ri(BitmaskOp::And, Size::W, S1, rb, u64::from(n - 1));
                } else {
                    self.e
                        .add_sub_rr_lsl(AddSubOp::Subs, Size::W, S1, Gpr::ZR, rb, 0);
                    self.e
                        .logic_ri(BitmaskOp::And, Size::W, S1, S1, u64::from(n - 1));
                }

                self.extend(ty, false, S0, ra);

                let d = gpr(cx.def_reg(self, dst));

                self.e.shift_rr(ShiftOp::Lsl, Size::W, d, S0, S1);
                self.e
                    .add_sub_rr_lsl(AddSubOp::Subs, Size::W, S1, Gpr::ZR, S1, 0);
                self.e
                    .add_sub_ri(AddSubOp::Add, Size::W, S1, S1, n as u16, false);
                self.e.shift_rr(ShiftOp::Lsr, Size::W, S0, S0, S1);
                self.e.logic_rr(LogicOp::Orr, Size::W, d, d, S0);
            }
            Bin::Float(f) => {
                let ra = fpr(cx.use_reg(self, a));
                let rb = fpr(cx.use_reg(self, b));
                let d = fpr(cx.def_reg(self, dst));

                self.e.farith(f, prec(ty), d, ra, rb);
            }
        }
    }

    /// Sets the flags for `a op b` on `ty`, extending narrow operands as `op` needs.
    pub(super) fn compare(&mut self, cx: &mut FuncCx<'_>, op: CmpOp, ty: Ty, a: Val, b: Val) {
        if ty.is_float() {
            let ra = fpr(cx.use_reg(self, a));
            let rb = fpr(cx.use_reg(self, b));

            self.e.fcmp(prec(ty), ra, rb);

            return;
        }

        let ra = gpr(cx.use_reg(self, a));

        if matches!(ty, Ty::I8 | Ty::I16) {
            let rb = gpr(cx.use_reg(self, b));
            let signed = signed_cmp(op);

            self.extend(ty, signed, S0, ra);
            self.extend(ty, signed, S1, rb);
            self.e.add_sub_rr(AddSubOp::Subs, Size::X, Gpr::ZR, S0, S1);

            return;
        }

        let sz = size(ty);

        match self.src(cx, b, &AddImm) {
            Src::Reg(rb) => self.e.add_sub_rr(AddSubOp::Subs, sz, Gpr::ZR, ra, gpr(rb)),
            Src::Imm(i) => {
                let (imm, shifted) = add_imm_ok(i.unsigned_abs()).expect("`AddImm` said it fits");
                let op = if i < 0 {
                    AddSubOp::Adds
                } else {
                    AddSubOp::Subs
                };

                self.e.add_sub_ri(op, sz, Gpr::ZR, ra, imm, shifted);
            }
        }
    }
}
