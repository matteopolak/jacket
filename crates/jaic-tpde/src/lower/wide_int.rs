//! `s128` and `u128` operations (`Intrinsic::WideInt`), on values in memory. Each value is two
//! 64-bit halves: addition, subtraction, the bitwise operations and comparisons are built from
//! them, and the rest calls the routines the system's runtime library provides (`__multi3`,
//! `__divti3`, `__ashlti3`, `__floattidf`...), which take and return a 128-bit integer as two
//! registers, low half first.
use jaic::ir::{CmpOp, Val, WideIntArith as Arith, WideIntOp};
use tpde_sys::jai::{self, Bin, Cmp, Ty};

use super::{Fx, R, Target};

/// A 128-bit integer as its low and high halves.
#[derive(Clone, Copy)]
pub(super) struct Pair {
    pub(super) lo: u32,
    pub(super) hi: u32,
}

impl Fx<'_, '_> {
    /// The 128-bit integer at the address IR value `v`.
    pub(super) fn load128(&mut self, v: Val) -> R<Pair> {
        let p = self.get_i64(v)?;
        let lo = self.f.load(Ty::I64, p);
        let at = self.f.offset(p, 8);
        let hi = self.f.load(Ty::I64, at);

        Ok(Pair {
            lo,
            hi,
        })
    }

    pub(super) fn store128(&mut self, v: Val, x: Pair) -> R<()> {
        let p = self.get_i64(v)?;

        self.f.store(Ty::I64, p, x.lo);
        let at = self.f.offset(p, 8);

        self.f.store(Ty::I64, at, x.hi);
        Ok(())
    }

    pub(super) fn const128(&mut self, lo: u64, hi: u64) -> Pair {
        Pair {
            lo: self.f.konst(Ty::I64, lo),
            hi: self.f.konst(Ty::I64, hi),
        }
    }

    /// The runtime routine `name` of the 128-bit and scalar arguments `args`, with a 128-bit
    /// result.
    fn call128(&mut self, name: &str, args: &[u32]) -> Pair {
        let sym = self.f.syms.helper(self.f.m, name);
        let r = self
            .f
            .call(Target::Sym(sym), args, &[Ty::I64, Ty::I64], false);

        Pair {
            lo: r[0],
            hi: r[1],
        }
    }

    pub(super) fn select128(&mut self, cond: u32, a: Pair, b: Pair) -> Pair {
        Pair {
            lo: self.f.select(Ty::I64, cond, a.lo, b.lo),
            hi: self.f.select(Ty::I64, cond, a.hi, b.hi),
        }
    }

    /// `cond` (an `I8` 0 or 1) as a 64-bit 0 or 1.
    fn bit64(&mut self, cond: u32) -> u32 {
        self.f.conv(jai::Conv::ZExt, Ty::I8, Ty::I64, cond)
    }

    fn add128(&mut self, x: Pair, y: Pair) -> Pair {
        let f = &mut self.f;
        let lo = f.bin(Bin::Add, Ty::I64, x.lo, y.lo);
        let carry = f.cmp(Cmp::ULt, Ty::I64, lo, x.lo);
        let carry = self.bit64(carry);
        let f = &mut self.f;
        let hi = f.bin(Bin::Add, Ty::I64, x.hi, y.hi);
        let hi = f.bin(Bin::Add, Ty::I64, hi, carry);

        Pair {
            lo,
            hi,
        }
    }

    fn sub128(&mut self, x: Pair, y: Pair) -> Pair {
        let f = &mut self.f;
        let lo = f.bin(Bin::Sub, Ty::I64, x.lo, y.lo);
        let borrow = f.cmp(Cmp::ULt, Ty::I64, x.lo, y.lo);
        let borrow = self.bit64(borrow);
        let f = &mut self.f;
        let hi = f.bin(Bin::Sub, Ty::I64, x.hi, y.hi);
        let hi = f.bin(Bin::Sub, Ty::I64, hi, borrow);

        Pair {
            lo,
            hi,
        }
    }

    fn halves(&mut self, op: Bin, x: Pair, y: Pair) -> Pair {
        Pair {
            lo: self.f.bin(op, Ty::I64, x.lo, y.lo),
            hi: self.f.bin(op, Ty::I64, x.hi, y.hi),
        }
    }

    fn eq128(&mut self, x: Pair, y: Pair) -> u32 {
        let d = self.halves(Bin::Xor, x, y);
        let any = self.f.bin(Bin::Or, Ty::I64, d.lo, d.hi);
        let zero = self.f.konst(Ty::I64, 0);

        self.f.cmp(Cmp::Eq, Ty::I64, any, zero)
    }

    /// `x op y` for an ordering: the high halves decide (signed or not, as `op`), and the low
    /// halves, always unsigned, when the high halves are equal.
    fn order128(&mut self, op: CmpOp, x: Pair, y: Pair) -> R<u32> {
        let (high, low) = match op {
            CmpOp::SLt => (Cmp::SLt, Cmp::ULt),
            CmpOp::SLe => (Cmp::SLt, Cmp::ULe),
            CmpOp::SGt => (Cmp::SGt, Cmp::UGt),
            CmpOp::SGe => (Cmp::SGt, Cmp::UGe),
            CmpOp::ULt => (Cmp::ULt, Cmp::ULt),
            CmpOp::ULe => (Cmp::ULt, Cmp::ULe),
            CmpOp::UGt => (Cmp::UGt, Cmp::UGt),
            CmpOp::UGe => (Cmp::UGt, Cmp::UGe),
            _ => return Err(format!("128-bit comparison {op:?}").into()),
        };
        let f = &mut self.f;
        let same = f.cmp(Cmp::Eq, Ty::I64, x.hi, y.hi);
        let by_high = f.cmp(high, Ty::I64, x.hi, y.hi);
        let by_low = f.cmp(low, Ty::I64, x.lo, y.lo);

        Ok(f.select(Ty::I8, same, by_low, by_high))
    }

    /// Whether the top bit of `hi` is set.
    fn negative(&mut self, hi: u32) -> u32 {
        let zero = self.f.konst(Ty::I64, 0);

        self.f.cmp(Cmp::SLt, Ty::I64, hi, zero)
    }

    /// `x / y` or `x % y`. `MIN / -1` wraps: the routine divides by 1 then and the result is
    /// `-x` (or 0), so it never sees the overflow.
    fn div128(&mut self, kind: Arith, signed: bool, x: Pair, y: Pair) -> Pair {
        let name = match (kind, signed) {
            (Arith::Div, true) => "__divti3",
            (Arith::Div, false) => "__udivti3",
            (_, true) => "__modti3",
            (_, false) => "__umodti3",
        };

        if !signed {
            return self.call128(name, &[x.lo, x.hi, y.lo, y.hi]);
        }

        let all = self.const128(u64::MAX, u64::MAX);
        let one = self.const128(1, 0);
        let by_minus_one = self.eq128(y, all);
        let safe = self.select128(by_minus_one, one, y);
        let r = self.call128(name, &[x.lo, x.hi, safe.lo, safe.hi]);
        let wrapped = if kind == Arith::Div {
            let zero = self.const128(0, 0);
            self.sub128(zero, x)
        } else {
            self.const128(0, 0)
        };

        self.select128(by_minus_one, wrapped, r)
    }

    /// Whether `x * y` overflows: the wrapped product divided back by a nonzero `y` is not `x`,
    /// or (signed) the product is `MIN * -1`.
    fn mul_overflows(&mut self, signed: bool, x: Pair, y: Pair) -> u32 {
        let r = self.call128("__multi3", &[x.lo, x.hi, y.lo, y.hi]);
        let zero = self.const128(0, 0);
        let one = self.const128(1, 0);
        let y_zero = self.eq128(y, zero);
        let divisor = self.select128(y_zero, one, y);
        let back = self.div128(Arith::Div, signed, r, divisor);
        let same = self.eq128(back, x);
        let f = &mut self.f;
        let no = f.konst(Ty::I8, 0);
        let differs = f.cmp(Cmp::Eq, Ty::I8, same, no);
        let mut overflow = f.select(Ty::I8, y_zero, no, differs);

        if signed {
            let min = self.const128(0, 1 << 63);
            let all = self.const128(u64::MAX, u64::MAX);
            let x_min = self.eq128(x, min);
            let y_minus_one = self.eq128(y, all);
            let f = &mut self.f;
            let both = f.bin(Bin::And, Ty::I8, x_min, y_minus_one);

            overflow = f.bin(Bin::Or, Ty::I8, overflow, both);
        }

        overflow
    }

    /// The float `x` (`F64`) toward zero, saturating at the type's bounds, NaN 0.
    fn float_to_wide(&mut self, x: u32, signed: bool) -> Pair {
        // The smallest value that saturates downward (for `u128` anything that truncates to a
        // negative number) and the smallest that saturates upward.
        let (down, up) = if signed {
            (-(2f64.powi(127)), 2f64.powi(127))
        } else {
            (-1.0, 2f64.powi(128))
        };
        let f = &mut self.f;
        let down = f.konst(Ty::F64, down.to_bits());
        let up = f.konst(Ty::F64, up.to_bits());
        let nan = f.cmp(Cmp::FNe, Ty::F64, x, x);
        let below = f.cmp(Cmp::FLe, Ty::F64, x, down);
        let above = f.cmp(Cmp::FGe, Ty::F64, x, up);
        let special = f.bin(Bin::Or, Ty::I8, below, above);
        let special = f.bin(Bin::Or, Ty::I8, special, nan);
        let zero = f.konst(Ty::F64, 0);
        let safe = f.select(Ty::F64, special, zero, x);
        let (name, min, max) = if signed {
            (
                "__fixdfti",
                self.const128(0, 1 << 63),
                self.const128(u64::MAX, u64::MAX >> 1),
            )
        } else {
            (
                "__fixunsdfti",
                self.const128(0, 0),
                self.const128(u64::MAX, u64::MAX),
            )
        };
        let converted = self.call128(name, &[safe]);
        let r = self.select128(above, max, converted);
        let r = self.select128(below, min, r);
        let zero = self.const128(0, 0);

        self.select128(nan, zero, r)
    }

    /// `WideInt(op, signed)`: the operands that are 128-bit integers are addresses.
    pub(super) fn wide_int(
        &mut self,
        op: WideIntOp,
        signed: bool,
        args: &[Val],
    ) -> R<Vec<(u32, Ty)>> {
        match op {
            WideIntOp::Arith(kind) => {
                let (x, y) = (self.load128(args[1])?, self.load128(args[2])?);
                let r = match kind {
                    Arith::Add => self.add128(x, y),
                    Arith::Sub => self.sub128(x, y),
                    Arith::Mul => self.call128("__multi3", &[x.lo, x.hi, y.lo, y.hi]),
                    Arith::Div | Arith::Rem => self.div128(kind, signed, x, y),
                    Arith::And => self.halves(Bin::And, x, y),
                    Arith::Or => self.halves(Bin::Or, x, y),
                    Arith::Xor => self.halves(Bin::Xor, x, y),
                };

                self.store128(args[0], r)?;
            }
            WideIntOp::Shl | WideIntOp::Shr => {
                let x = self.load128(args[1])?;
                let n = self.get_i64(args[2])?;
                // A shift by 128 or more moves every bit out; the routines take 0 to 127.
                let f = &mut self.f;
                let max = f.konst(Ty::I64, 127);
                let past = f.cmp(Cmp::UGt, Ty::I64, n, max);
                let amount = f.select(Ty::I64, past, max, n);
                let amount = f.conv(jai::Conv::Trunc, Ty::I64, Ty::I32, amount);
                let name = match (op, signed) {
                    (WideIntOp::Shl, _) => "__ashlti3",
                    (_, true) => "__ashrti3",
                    (_, false) => "__lshrti3",
                };
                let shifted = self.call128(name, &[x.lo, x.hi, amount]);
                // The arithmetic right shift by 127 already gives the sign everywhere.
                let r = if op == WideIntOp::Shr && signed {
                    shifted
                } else {
                    let zero = self.const128(0, 0);
                    self.select128(past, zero, shifted)
                };

                self.store128(args[0], r)?;
            }
            WideIntOp::Neg => {
                let x = self.load128(args[1])?;
                let zero = self.const128(0, 0);
                let r = self.sub128(zero, x);

                self.store128(args[0], r)?;
            }
            WideIntOp::Not => {
                let x = self.load128(args[1])?;
                let all = self.const128(u64::MAX, u64::MAX);
                let r = self.halves(Bin::Xor, x, all);

                self.store128(args[0], r)?;
            }
            WideIntOp::Cmp(cmp) => {
                let (x, y) = (self.load128(args[0])?, self.load128(args[1])?);
                let r = match cmp {
                    CmpOp::Eq => self.eq128(x, y),
                    CmpOp::Ne => {
                        let eq = self.eq128(x, y);
                        let no = self.f.konst(Ty::I8, 0);

                        self.f.cmp(Cmp::Eq, Ty::I8, eq, no)
                    }
                    _ => self.order128(cmp, x, y)?,
                };

                return Ok(vec![(r, Ty::I8)]);
            }
            WideIntOp::Overflows(kind) => {
                let (x, y) = (self.load128(args[0])?, self.load128(args[1])?);
                let r = match (kind, signed) {
                    // Unsigned: the sum wrapped below `x`, or `y` is above `x`.
                    (Arith::Add, false) => {
                        let sum = self.add128(x, y);
                        self.order128(CmpOp::ULt, sum, x)?
                    }
                    (Arith::Sub, false) => self.order128(CmpOp::ULt, x, y)?,
                    // Signed: the result's sign differs from both operands' (a sum) or from
                    // `x`'s where the operands' signs differ (a difference).
                    (Arith::Add | Arith::Sub, true) => {
                        let r = if kind == Arith::Add {
                            self.add128(x, y)
                        } else {
                            self.sub128(x, y)
                        };
                        let f = &mut self.f;
                        let x_flip = f.bin(Bin::Xor, Ty::I64, x.hi, r.hi);
                        let other = if kind == Arith::Add {
                            f.bin(Bin::Xor, Ty::I64, y.hi, r.hi)
                        } else {
                            f.bin(Bin::Xor, Ty::I64, x.hi, y.hi)
                        };
                        let both = f.bin(Bin::And, Ty::I64, x_flip, other);

                        self.negative(both)
                    }
                    (Arith::Mul, _) => self.mul_overflows(signed, x, y),
                    _ => {
                        return Err(
                            "overflow check of a 128-bit operation that cannot overflow".into()
                        );
                    }
                };

                return Ok(vec![(r, Ty::I8)]);
            }
            WideIntOp::FromS64 | WideIntOp::FromU64 => {
                let lo = self.get_i64(args[1])?;
                let hi = if op == WideIntOp::FromS64 {
                    let sign = self.f.konst(Ty::I64, 63);
                    self.f.bin(Bin::AShr, Ty::I64, lo, sign)
                } else {
                    self.f.konst(Ty::I64, 0)
                };

                self.store128(
                    args[0],
                    Pair {
                        lo,
                        hi,
                    },
                )?;
            }
            WideIntOp::ToI64 => {
                let x = self.load128(args[0])?;

                return Ok(vec![(x.lo, Ty::I64)]);
            }
            WideIntOp::FromF64 | WideIntOp::FromF32 => {
                let (x, t) = self.get(args[1])?;
                // Widening a `float32` is exact, so one routine serves both.
                let x = if t == Ty::F32 {
                    self.f.conv(jai::Conv::FExt, Ty::F32, Ty::F64, x)
                } else {
                    x
                };
                let r = self.float_to_wide(x, signed);

                self.store128(args[0], r)?;
            }
            WideIntOp::ToF64 | WideIntOp::ToF32 => {
                let x = self.load128(args[0])?;
                let (name, t) = match (op, signed) {
                    (WideIntOp::ToF64, true) => ("__floattidf", Ty::F64),
                    (WideIntOp::ToF64, false) => ("__floatuntidf", Ty::F64),
                    (_, true) => ("__floattisf", Ty::F32),
                    (_, false) => ("__floatuntisf", Ty::F32),
                };
                let r = self
                    .f
                    .call_c(name, &[x.lo, x.hi], Some(t))
                    .expect("a result");

                return Ok(vec![(r, t)]);
            }
        }

        Ok(Vec::new())
    }
}
