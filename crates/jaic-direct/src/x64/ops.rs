//! Integer and float operations: arithmetic, division with its checks, shifts, compares and
//! conversions, on values kept zero-extended from their type's width.
use jaic::ir::{BinOp, CheckReason, CmpOp, ConvOp, Ty, UnOp, Val};
use jaic_asm::Prec;
use jaic_asm::x64::{Alu, Cond, Emit, FArith, Gpr, Shift, Size, Xmm};

use super::lower::{
    Opnd, X64Lower, arith_size, bits_of, gpr, imm_at, int_cond, mask, prec, sext, size_of, xmm,
};
use crate::func::cx::FuncCx;
use crate::reg::{PReg, RegClass, RegSet};

impl<E: Emit> X64Lower<'_, E> {
    pub(super) fn bin(&mut self, cx: &mut FuncCx<'_>, dst: Val, op: BinOp, ty: Ty, a: Val, b: Val) {
        let size = arith_size(ty);

        match op {
            BinOp::FAdd | BinOp::FSub | BinOp::FMul | BinOp::FDiv => {
                let p = prec(ty);
                let rb = self.float_use(cx, b, p);
                let d = xmm(cx.def_reuse(self, dst, a));
                let f = match op {
                    BinOp::FAdd => FArith::Add,
                    BinOp::FSub => FArith::Sub,
                    BinOp::FMul => FArith::Mul,
                    _ => FArith::Div,
                };

                self.e.farith(f, p, d, rb);
            }
            BinOp::Add | BinOp::Sub | BinOp::And | BinOp::Or | BinOp::Xor | BinOp::Mul => {
                let imm = self.konst(b).and_then(|c| imm_at(size, c));

                if let Some(imm) = imm {
                    let d = gpr(cx.def_reuse(self, dst, a));

                    match op {
                        BinOp::Mul if imm == 1 => {}
                        BinOp::Mul => self.e.imul_rri(size, d, d, imm),
                        _ => self.e.alu_ri(alu_of(op), size, d, imm),
                    }

                    // Nothing was written over `d` when the factor is one: it holds `ty` already.
                    if !(op == BinOp::Mul && imm == 1) {
                        self.ext_result(ty, d);
                    }

                    return;
                }

                let rb = self.int_use(cx, b);
                let d = gpr(cx.def_reuse(self, dst, a));

                match op {
                    BinOp::Mul => self.e.imul_rr(size, d, rb),
                    _ => self.e.alu_rr(alu_of(op), size, d, rb),
                }

                self.ext_result(ty, d);
            }
            BinOp::SDiv | BinOp::SRem | BinOp::UDiv | BinOp::URem => {
                self.divide(cx, dst, op, ty, a, b);
            }
            BinOp::Shl | BinOp::LShr | BinOp::AShr | BinOp::Rotl | BinOp::Rotr => {
                self.shift(cx, dst, op, ty, a, b);
            }
        }
    }

    /// [`Self::ext`] for `r` as an operation of [`arith_size`] left it: a 32-bit one has cleared
    /// the upper half.
    fn ext_result(&mut self, ty: Ty, r: Gpr) {
        if ty != Ty::I32 {
            self.ext(ty, r);
        }
    }

    fn divide(&mut self, cx: &mut FuncCx<'_>, dst: Val, op: BinOp, ty: Ty, a: Val, b: Val) {
        let signed = matches!(op, BinOp::SDiv | BinOp::SRem);
        let rem = matches!(op, BinOp::SRem | BinOp::URem);
        let size = arith_size(ty);
        let divisor = self.konst(b).map(|c| mask(ty, c));
        let (rax, rdx) = (PReg::int(0), PReg::int(2));

        cx.use_reg_in(self, a, rax);
        cx.copy_to(self, b, PReg::int(11));
        // The division writes both: `a` stays in `rax` only as this instruction's operand.
        cx.clobber(self, RegSet::of(&[rax, rdx]));
        cx.def_in(
            self,
            dst,
            if rem {
                rdx
            } else {
                rax
            },
        );

        // Both operands extended at the type's width, then divided at 32 or 64 bits.
        match (ty, signed) {
            (Ty::I8 | Ty::I16, true) => {
                self.e.movsx_rr(size_of(ty), Size::B4, Gpr::RAX, Gpr::RAX);
                self.e.movsx_rr(size_of(ty), Size::B4, Gpr::R11, Gpr::R11);
            }
            (Ty::I8 | Ty::I16, false) => {
                self.e.movzx_rr(size_of(ty), Gpr::RAX, Gpr::RAX);
                self.e.movzx_rr(size_of(ty), Gpr::R11, Gpr::R11);
            }
            _ => {}
        }

        if divisor.is_none_or(|c| c == 0) {
            self.e.test_rr(size, Gpr::R11, Gpr::R11);
            self.check(
                Cond::E,
                CheckReason::DivideByZero,
                Opnd::Imm(0),
                Opnd::Imm(0),
            );
        }

        // `MIN / -1` faults at 32 and 64 bits; the IR wraps to `MIN`, remainder 0.
        let minus_one =
            signed && !matches!(ty, Ty::I8 | Ty::I16) && divisor.is_none_or(|c| sext(ty, c) == -1);
        let done = self.e.label();

        if minus_one {
            let normal = self.e.label();

            self.e.alu_ri(Alu::Cmp, size, Gpr::R11, -1);
            self.e.jcc(Cond::Ne, normal);

            if rem {
                self.e.alu_rr(Alu::Xor, Size::B4, Gpr::RDX, Gpr::RDX);
            } else {
                self.e.neg_r(size, Gpr::RAX);
            }

            self.e.jmp(done);
            self.e.bind(normal);
        }

        if signed {
            self.e.sign_extend_acc(size);
            self.e.idiv_r(size, Gpr::R11);
        } else {
            self.e.alu_rr(Alu::Xor, Size::B4, Gpr::RDX, Gpr::RDX);
            self.e.div_r(size, Gpr::R11);
        }

        self.e.bind(done);
        self.ext(
            ty,
            if rem {
                Gpr::RDX
            } else {
                Gpr::RAX
            },
        );
    }

    fn shift(&mut self, cx: &mut FuncCx<'_>, dst: Val, op: BinOp, ty: Ty, a: Val, b: Val) {
        let bits = bits_of(ty);

        if let Some(c) = self.konst(b).map(|c| mask(cx.ty(b), c)) {
            let d = gpr(cx.def_reuse(self, dst, a));

            match op {
                BinOp::Rotl | BinOp::Rotr => {
                    let n = (c % u64::from(bits)) as u8;
                    let s = if op == BinOp::Rotl {
                        Shift::Rol
                    } else {
                        Shift::Ror
                    };

                    if n != 0 {
                        self.e.shift_ri(s, size_of(ty), d, n);
                    }
                }
                BinOp::AShr => {
                    self.e.movsx_rr_to8(ty, d);
                    self.e.shift_ri(Shift::Sar, Size::B8, d, c.min(63) as u8);
                }
                _ if c >= u64::from(bits) => {
                    self.e.alu_rr(Alu::Xor, Size::B4, d, d);
                }
                // At 32 bits the shift itself leaves the upper half clear.
                BinOp::Shl | BinOp::LShr if ty == Ty::I32 => {
                    let s = if op == BinOp::Shl {
                        Shift::Shl
                    } else {
                        Shift::Shr
                    };

                    self.e.shift_ri(s, Size::B4, d, c as u8);

                    return;
                }
                BinOp::Shl => self.e.shift_ri(Shift::Shl, Size::B8, d, c as u8),
                _ => {
                    self.ext(ty, d);
                    self.e.shift_ri(Shift::Shr, Size::B8, d, c as u8);
                }
            }

            self.ext(ty, d);

            return;
        }

        let rcx = PReg::int(1);

        cx.use_reg_in(self, b, rcx);

        let d = gpr(cx.def_reuse(self, dst, a));
        let other = gpr(cx.temp(self, RegClass::Int));
        // A result that is also the count (`x << x`) is computed beside it.
        let w = if d == Gpr::RCX {
            Gpr::R11
        } else {
            d
        };

        if w != d {
            self.e.mov_rr(Size::B8, w, d);
        }

        match op {
            BinOp::Rotl | BinOp::Rotr => {
                let s = if op == BinOp::Rotl {
                    Shift::Rol
                } else {
                    Shift::Ror
                };

                self.ext(ty, w);
                self.e.shift_cl(s, size_of(ty), w);
            }
            BinOp::AShr => {
                self.e.movsx_rr_to8(ty, w);
                self.e.mov_rr(Size::B8, other, w);
                self.e.shift_ri(Shift::Sar, Size::B8, other, 63);
                self.e.shift_cl(Shift::Sar, Size::B8, w);
                self.e.alu_ri(Alu::Cmp, Size::B8, Gpr::RCX, 63);
                self.e.cmovcc(Cond::A, Size::B8, w, other);
            }
            _ => {
                let s = if op == BinOp::Shl {
                    Shift::Shl
                } else {
                    self.ext(ty, w);
                    Shift::Shr
                };

                self.e.shift_cl(s, Size::B8, w);
                self.e.alu_rr(Alu::Xor, Size::B4, other, other);
                self.e.alu_ri(Alu::Cmp, Size::B8, Gpr::RCX, 63);
                self.e.cmovcc(Cond::A, Size::B8, w, other);
            }
        }

        self.ext(ty, w);

        if w != d {
            self.e.mov_rr(Size::B8, d, w);
        }
    }

    pub(super) fn un(&mut self, cx: &mut FuncCx<'_>, dst: Val, op: UnOp, ty: Ty, a: Val) {
        match op {
            UnOp::FNeg => {
                let p = prec(ty);
                let d = xmm(cx.def_reuse(self, dst, a));

                self.sign_mask(p);
                self.e.fxor(p, d, self.xs);
            }
            UnOp::Neg | UnOp::Not => {
                let d = gpr(cx.def_reuse(self, dst, a));

                if op == UnOp::Neg {
                    self.e.neg_r(arith_size(ty), d);
                } else {
                    self.e.not_r(arith_size(ty), d);
                }

                self.ext(ty, d);
            }
        }
    }

    /// `xmm15` = the sign bit of precision `p`.
    pub(super) fn sign_mask(&mut self, p: Prec) {
        let bits: u64 = match p {
            Prec::F32 => 0x8000_0000,
            Prec::F64 => 1 << 63,
        };

        self.e.mov_ri(Size::B8, Gpr::R11, bits as i64);
        self.e.fbits_from_gpr(Prec::F64, self.xs, Gpr::R11);
    }

    pub(super) fn icmp(
        &mut self,
        cx: &mut FuncCx<'_>,
        dst: Val,
        op: CmpOp,
        ty: Ty,
        a: Val,
        b: Val,
    ) {
        self.int_compare(cx, ty, a, b);

        // The moves a result's register may need leave the flags alone.
        let d = gpr(cx.def_reg(self, dst));

        self.e.setcc(int_cond(op), d);
        self.e.movzx_rr(Size::B1, d, d);
    }

    /// `cmp a, b` at `ty`'s width: the flags of an integer compare, for `setcc` or a branch.
    pub(super) fn int_compare(&mut self, cx: &mut FuncCx<'_>, ty: Ty, a: Val, b: Val) {
        let size = size_of(ty);
        let ra = self.int_use(cx, a);

        if let Some(imm) = self.konst(b).and_then(|c| imm_at(size, c)) {
            self.e.alu_ri(Alu::Cmp, size, ra, imm);
        } else {
            let rb = self.int_use(cx, b);

            self.e.alu_rr(Alu::Cmp, size, ra, rb);
        }
    }

    pub(super) fn fcmp(
        &mut self,
        cx: &mut FuncCx<'_>,
        dst: Val,
        op: CmpOp,
        ty: Ty,
        a: Val,
        b: Val,
    ) {
        let p = prec(ty);
        let ra = self.float_use(cx, a, p);
        let rb = self.float_use(cx, b, p);
        let d = gpr(cx.def_reg(self, dst));

        // Unordered sets ZF, PF and CF: "above" and "above or equal" are false for NaN.
        match op {
            CmpOp::FEq | CmpOp::FNe => {
                self.e.fcmp(p, ra, rb);

                if op == CmpOp::FEq {
                    self.e.setcc(Cond::E, d);
                    self.e.setcc(Cond::Np, Gpr::R11);
                    self.e.alu_rr(Alu::And, Size::B1, d, Gpr::R11);
                } else {
                    self.e.setcc(Cond::Ne, d);
                    self.e.setcc(Cond::P, Gpr::R11);
                    self.e.alu_rr(Alu::Or, Size::B1, d, Gpr::R11);
                }
            }
            CmpOp::FLt | CmpOp::FLe => {
                self.e.fcmp(p, rb, ra);
                self.e.setcc(
                    if op == CmpOp::FLt {
                        Cond::A
                    } else {
                        Cond::Ae
                    },
                    d,
                );
            }
            _ => {
                self.e.fcmp(p, ra, rb);
                self.e.setcc(
                    if op == CmpOp::FGt {
                        Cond::A
                    } else {
                        Cond::Ae
                    },
                    d,
                );
            }
        }

        self.e.movzx_rr(Size::B1, d, d);
    }

    pub(super) fn conv(
        &mut self,
        cx: &mut FuncCx<'_>,
        dst: Val,
        op: ConvOp,
        from: Ty,
        to: Ty,
        src: Val,
    ) {
        match op {
            ConvOp::Trunc | ConvOp::ZExt | ConvOp::SExt => {
                let s = self.int_use(cx, src);
                let d = gpr(cx.def_reg(self, dst));

                match op {
                    ConvOp::SExt if size_of(from) != Size::B8 => {
                        self.e.movsx_rr(size_of(from), Size::B8, d, s);
                    }
                    ConvOp::ZExt => match size_of(from) {
                        Size::B1 => self.e.movzx_rr(Size::B1, d, s),
                        Size::B2 => self.e.movzx_rr(Size::B2, d, s),
                        Size::B4 => self.e.mov_rr(Size::B4, d, s),
                        Size::B8 => self.e.mov_rr(Size::B8, d, s),
                    },
                    _ => self.e.mov_rr(Size::B8, d, s),
                }

                self.ext(to, d);
            }
            ConvOp::Bitcast => {
                let s = cx.use_reg(self, src);
                let d = cx.def_reg(self, dst);

                match (d.class(), s.class()) {
                    (RegClass::Int, RegClass::Int) => {
                        self.e.mov_rr(Size::B8, gpr(d), gpr(s));
                        self.ext(to, gpr(d));
                    }
                    (RegClass::Float, RegClass::Float) => {
                        self.e.fmov_rr(Prec::F64, xmm(d), xmm(s));
                    }
                    (RegClass::Int, RegClass::Float) => {
                        self.e.fbits_to_gpr(prec(from), gpr(d), xmm(s));
                        self.ext(to, gpr(d));
                    }
                    (RegClass::Float, RegClass::Int) => {
                        self.e.fbits_from_gpr(prec(to), xmm(d), gpr(s));
                    }
                }
            }
            ConvOp::FExt | ConvOp::FTrunc => {
                let s = self.float_use(cx, src, prec(from));
                let d = xmm(cx.def_reg(self, dst));

                if prec(from) == prec(to) {
                    self.e.fmov_rr(Prec::F64, d, s);
                } else {
                    self.e.cvt_f_to_f(prec(from), d, s);
                }
            }
            ConvOp::SToF | ConvOp::UToF => {
                let s = self.int_use(cx, src);
                let d = xmm(cx.def_reg(self, dst));
                let p = prec(to);

                self.int_to_float(op == ConvOp::SToF, from, p, d, s);
            }
            ConvOp::FToS | ConvOp::FToU => {
                let s = self.float_use(cx, src, prec(from));
                let d = gpr(cx.def_reg(self, dst));
                let t = xmm(cx.temp(self, RegClass::Float));

                self.float_to_int(op == ConvOp::FToS, prec(from), to, d, s, t);
            }
        }
    }

    /// `d` = the integer `s` of type `from` as a float.
    fn int_to_float(&mut self, signed: bool, from: Ty, p: Prec, d: Xmm, s: Gpr) {
        if signed {
            if size_of(from) == Size::B8 {
                self.e.cvt_int_to_f(Size::B8, p, d, s);
            } else {
                self.e.movsx_rr(size_of(from), Size::B8, Gpr::R11, s);
                self.e.cvt_int_to_f(Size::B8, p, d, Gpr::R11);
            }

            return;
        }

        if size_of(from) != Size::B8 {
            match size_of(from) {
                Size::B1 => self.e.movzx_rr(Size::B1, Gpr::R11, s),
                Size::B2 => self.e.movzx_rr(Size::B2, Gpr::R11, s),
                _ => self.e.mov_rr(Size::B4, Gpr::R11, s),
            }

            self.e.cvt_int_to_f(Size::B8, p, d, Gpr::R11);

            return;
        }

        // The top bit set: halve with the lost bit kept as a sticky bit, convert, double.
        let (big, done) = (self.e.label(), self.e.label());

        self.e.test_rr(Size::B8, s, s);
        self.e.jcc(Cond::S, big);
        self.e.cvt_int_to_f(Size::B8, p, d, s);
        self.e.jmp(done);
        self.e.bind(big);
        self.e.mov_rr(Size::B8, Gpr::R11, s);
        self.e.shift_ri(Shift::Shr, Size::B8, Gpr::R11, 1);
        self.e.push(s);
        self.e.alu_ri(Alu::And, Size::B8, s, 1);
        self.e.alu_rr(Alu::Or, Size::B8, Gpr::R11, s);
        self.e.pop(s);
        self.e.cvt_int_to_f(Size::B8, p, d, Gpr::R11);
        self.e.farith(FArith::Add, p, d, d);
        self.e.bind(done);
    }

    /// `d` = the float `s` truncated toward zero and saturated to `to`; NaN is 0. `t` is a free
    /// float register.
    fn float_to_int(&mut self, signed: bool, p: Prec, to: Ty, d: Gpr, s: Xmm, t: Xmm) {
        let done = self.e.label();

        if !signed && size_of(to) == Size::B8 {
            // At or above 2^63: convert x - 2^63 and set the top bit; 2^64 and above saturate.
            let (big, sat) = (self.e.label(), self.e.label());
            let two63 = match p {
                Prec::F32 => u64::from((9_223_372_036_854_775_808.0f32).to_bits()),
                Prec::F64 => (9_223_372_036_854_775_808.0f64).to_bits(),
            };

            self.e.mov_ri(Size::B8, Gpr::R11, two63 as i64);
            self.e.fbits_from_gpr(p, self.xs, Gpr::R11);
            self.e.fcmp(p, s, self.xs);
            self.e.jcc(Cond::Ae, big);
            self.e.cvt_f_to_int_trunc(p, Size::B8, d, s);
            self.e.alu_rr(Alu::Xor, Size::B4, Gpr::R11, Gpr::R11);
            self.e.test_rr(Size::B8, d, d);
            self.e.cmovcc(Cond::S, Size::B8, d, Gpr::R11);
            self.e.jmp(done);
            self.e.bind(big);
            self.e.fmov_rr(Prec::F64, t, s);
            self.e.farith(FArith::Sub, p, t, self.xs);
            self.e.cvt_f_to_int_trunc(p, Size::B8, d, t);
            self.e.alu_ri(Alu::Cmp, Size::B8, d, 1);
            self.e.jcc(Cond::O, sat);
            self.e.mov_ri(Size::B8, Gpr::R11, i64::MIN);
            self.e.alu_rr(Alu::Xor, Size::B8, d, Gpr::R11);
            self.e.jmp(done);
            self.e.bind(sat);
            self.e.mov_ri(Size::B8, d, -1);
            self.e.bind(done);

            return;
        }

        // A signed 64-bit conversion; `i64::MIN` back means NaN or out of range.
        let (fix, nan, ok) = (self.e.label(), self.e.label(), self.e.label());

        self.e.cvt_f_to_int_trunc(p, Size::B8, d, s);
        self.e.alu_ri(Alu::Cmp, Size::B8, d, 1);
        self.e.jcc(Cond::O, fix);
        self.e.bind(ok);

        let (lo, hi): (i64, i64) = match (signed, to) {
            (true, Ty::I8) => (i64::from(i8::MIN), i64::from(i8::MAX)),
            (true, Ty::I16) => (i64::from(i16::MIN), i64::from(i16::MAX)),
            (true, Ty::I32) => (i64::from(i32::MIN), i64::from(i32::MAX)),
            (true, _) => (i64::MIN, i64::MAX),
            (false, Ty::I8) => (0, i64::from(u8::MAX)),
            (false, Ty::I16) => (0, i64::from(u16::MAX)),
            (false, _) => (0, i64::from(u32::MAX)),
        };

        if size_of(to) != Size::B8 || !signed {
            self.e.mov_ri(Size::B8, Gpr::R11, hi);
            self.e.alu_rr(Alu::Cmp, Size::B8, d, Gpr::R11);
            self.e.cmovcc(Cond::G, Size::B8, d, Gpr::R11);
            self.e.mov_ri(Size::B8, Gpr::R11, lo);
            self.e.alu_rr(Alu::Cmp, Size::B8, d, Gpr::R11);
            self.e.cmovcc(Cond::L, Size::B8, d, Gpr::R11);
        }

        self.ext(to, d);
        self.e.jmp(done);

        // Out of range or NaN: NaN is 0, positive values saturate high, negative ones low.
        self.e.bind(fix);
        self.e.fcmp(p, s, s);
        self.e.jcc(Cond::P, nan);
        self.e.fxor(Prec::F64, self.xs, self.xs);
        self.e.fcmp(p, s, self.xs);
        self.e.jcc(Cond::Be, ok);
        self.e.mov_ri(Size::B8, d, i64::MAX);
        self.e.jmp(ok);
        self.e.bind(nan);
        self.e.alu_rr(Alu::Xor, Size::B4, d, d);
        self.e.bind(done);
    }
}

fn alu_of(op: BinOp) -> Alu {
    match op {
        BinOp::Add => Alu::Add,
        BinOp::Sub => Alu::Sub,
        BinOp::And => Alu::And,
        BinOp::Or => Alu::Or,
        _ => Alu::Xor,
    }
}

/// Small helpers the trait does not have.
trait EmitExt {
    /// Sign-extends a value of `ty` in `r` to 64 bits.
    fn movsx_rr_to8(&mut self, ty: Ty, r: Gpr);
}

impl<E: Emit> EmitExt for E {
    fn movsx_rr_to8(&mut self, ty: Ty, r: Gpr) {
        if size_of(ty) != Size::B8 {
            self.movsx_rr(size_of(ty), Size::B8, r, r);
        }
    }
}
