//! Arithmetic and conversions: the checks and the wrapping, clamping and saturating the
//! Cranelift lowering gives them.
use jaic::ir::{self, BinOp, ConvOp, Val};
use tpde_sys::jai::{self, Ty};

use super::{Flat, Fx, R, mask, sign_extend, ty};

impl Fx<'_, '_> {
    pub(super) fn bin(&mut self, op: BinOp, t: ir::Ty, a: Val, b: Val) -> R<u32> {
        let x = self.get_as(a, t)?;
        let y = self.get_as(b, t)?;
        let it = ty(t)?;

        if t.is_float() {
            let op = match op {
                BinOp::FAdd => jai::Bin::FAdd,
                BinOp::FSub => jai::Bin::FSub,
                BinOp::FMul => jai::Bin::FMul,
                BinOp::FDiv => jai::Bin::FDiv,
                _ => return Err("integer operation on floats".into()),
            };

            return Ok(self.f.bin(op, it, x, y));
        }

        let bits = it.bits();
        let konst = self.consts[b.0 as usize].map(|c| c & mask(bits));
        let f = &mut self.f;

        Ok(match op {
            BinOp::Add => f.bin(jai::Bin::Add, it, x, y),
            BinOp::Sub => f.bin(jai::Bin::Sub, it, x, y),
            BinOp::Mul => f.bin(jai::Bin::Mul, it, x, y),
            BinOp::And => f.bin(jai::Bin::And, it, x, y),
            BinOp::Or => f.bin(jai::Bin::Or, it, x, y),
            BinOp::Xor => f.bin(jai::Bin::Xor, it, x, y),
            BinOp::UDiv | BinOp::URem => {
                // A constant divisor needs no check (the common `x % 2`).
                if konst.is_none_or(|c| c == 0) {
                    self.zero_check(it, y);
                }

                let op = if op == BinOp::UDiv {
                    jai::Bin::UDiv
                } else {
                    jai::Bin::URem
                };

                self.f.bin(op, it, x, y)
            }
            BinOp::SDiv | BinOp::SRem => {
                let signed = konst.map(|c| sign_extend(c, bits));

                if signed.is_none_or(|c| c == 0) {
                    self.zero_check(it, y);
                }

                let f = &mut self.f;
                let div = op == BinOp::SDiv;
                let flat_op = if div {
                    jai::Bin::SDiv
                } else {
                    jai::Bin::SRem
                };

                if signed.is_some_and(|c| c != 0 && c != -1) {
                    f.bin(flat_op, it, x, y)
                } else {
                    // x / -1 overflows (and faults) for the most negative x; the IR wraps.
                    let all_ones = f.konst(it, u64::MAX);
                    let minus_one = f.cmp(jai::Cmp::Eq, it, y, all_ones);
                    let one = f.konst(it, 1);
                    let safe = f.select(it, minus_one, one, y);
                    let r = f.bin(flat_op, it, x, safe);
                    let other = if div {
                        f.un(jai::Un::Neg, it, x)
                    } else {
                        f.konst(it, 0)
                    };

                    f.select(it, minus_one, other, r)
                }
            }
            BinOp::Shl | BinOp::LShr => {
                let op = if op == BinOp::Shl {
                    jai::Bin::Shl
                } else {
                    jai::Bin::LShr
                };

                // A shift by the width or more gives 0.
                match konst {
                    Some(c) if c < u64::from(bits) => f.bin(op, it, x, y),
                    Some(_) => f.konst(it, 0),
                    None => {
                        let width = f.konst(it, u64::from(bits));
                        let out = f.cmp(jai::Cmp::UGe, it, y, width);
                        let r = f.bin(op, it, x, y);
                        let zero = f.konst(it, 0);

                        f.select(it, out, zero, r)
                    }
                }
            }
            BinOp::AShr => match konst {
                Some(c) if c < u64::from(bits) => f.bin(jai::Bin::AShr, it, x, y),
                Some(_) => {
                    let most = f.konst(it, u64::from(bits - 1));
                    f.bin(jai::Bin::AShr, it, x, most)
                }
                None => {
                    let width = f.konst(it, u64::from(bits));
                    let out = f.cmp(jai::Cmp::UGe, it, y, width);
                    let most = f.konst(it, u64::from(bits - 1));
                    let amount = f.select(it, out, most, y);

                    f.bin(jai::Bin::AShr, it, x, amount)
                }
            },
            BinOp::Rotl => f.bin(jai::Bin::RotL, it, x, y),
            BinOp::Rotr => f.bin(jai::Bin::RotR, it, x, y),
            BinOp::FAdd | BinOp::FSub | BinOp::FMul | BinOp::FDiv => {
                return Err("float operation on integers".into());
            }
        })
    }

    pub(super) fn conv(&mut self, op: ConvOp, from: ir::Ty, to: ir::Ty, src: Val) -> R<u32> {
        let v = self.get_as(src, from)?;
        let (have, want) = (ty(from)?, ty(to)?);
        let f = &mut self.f;

        Ok(match op {
            ConvOp::Trunc if have.bits() > want.bits() => f.conv(jai::Conv::Trunc, have, want, v),
            ConvOp::ZExt if have.bits() < want.bits() => f.conv(jai::Conv::ZExt, have, want, v),
            ConvOp::SExt if have.bits() < want.bits() => f.conv(jai::Conv::SExt, have, want, v),
            ConvOp::Trunc | ConvOp::ZExt | ConvOp::SExt | ConvOp::Bitcast => {
                f.coerce(v, have, want)
            }
            ConvOp::FToS | ConvOp::FToU => float_to_int(f, op == ConvOp::FToS, v, have, want),
            ConvOp::SToF | ConvOp::UToF => {
                let signed = op == ConvOp::SToF;
                // Through 64 bits: the instruction takes 32- and 64-bit integers.
                let (v, have) = if have.bits() < 32 {
                    let ext = if signed {
                        jai::Conv::SExt
                    } else {
                        jai::Conv::ZExt
                    };

                    (f.conv(ext, have, Ty::I64, v), Ty::I64)
                } else {
                    (v, have)
                };
                let op = if signed {
                    jai::Conv::SToF
                } else {
                    jai::Conv::UToF
                };

                f.conv(op, have, want, v)
            }
            ConvOp::FExt if have != want => f.conv(jai::Conv::FExt, have, want, v),
            ConvOp::FTrunc if have != want => f.conv(jai::Conv::FTrunc, have, want, v),
            ConvOp::FExt | ConvOp::FTrunc => v,
        })
    }
}

/// A saturating float to integer conversion; narrow results saturate to their own range.
fn float_to_int(f: &mut Flat<'_, '_>, signed: bool, v: u32, have: Ty, want: Ty) -> u32 {
    let op = if signed {
        jai::Conv::FToS
    } else {
        jai::Conv::FToU
    };

    if want.bits() >= 32 {
        return f.conv(op, have, want, v);
    }

    let bits = want.bits();
    let r = f.conv(op, have, Ty::I32, v);
    let wide = if signed {
        let max = f.konst(Ty::I32, (1u64 << (bits - 1)) - 1);
        let min = f.konst(Ty::I32, (-(1i64 << (bits - 1))) as u64);
        let below = f.cmp(jai::Cmp::SLt, Ty::I32, r, max);
        let r = f.select(Ty::I32, below, r, max);
        let above = f.cmp(jai::Cmp::SGt, Ty::I32, r, min);

        f.select(Ty::I32, above, r, min)
    } else {
        let max = f.konst(Ty::I32, (1u64 << bits) - 1);
        let below = f.cmp(jai::Cmp::ULt, Ty::I32, r, max);

        f.select(Ty::I32, below, r, max)
    };

    f.conv(jai::Conv::Trunc, Ty::I32, want, wide)
}
