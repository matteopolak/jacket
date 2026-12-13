//! `s128` and `u128` operations (`Intrinsic::WideInt`), on values in memory. Cranelift has a
//! native `i128` for everything but division, remainder, the overflow check of a product and
//! float conversions: division and conversions call the routines the system's runtime library
//! provides (`__divti3`, `__floattidf`...), and the product check is built from 64-bit pieces.
use cranelift_codegen::ir::{
    InstBuilder, MemFlagsData, Value,
    condcodes::{FloatCC, IntCC},
    types,
};
use jaic::abi::Arch;
use jaic::ir::{Intrinsic, Val, WideIntArith as Arith, WideIntOp};

use super::R;
use super::data::Helper;
use super::function::Cx;
use super::inst::int_cc;

/// Whether `op` is compiled for `arch`. Division, remainder and float conversions call runtime
/// routines that Windows toolchains do not have; there `Runtime_Support` does them (`wide_int_op`
/// in `jaic::sema::wide`), and a program built without it goes to LLVM.
pub(crate) fn supported(op: WideIntOp, arch: Arch) -> bool {
    arch != Arch::Win64
        || !matches!(
            op,
            WideIntOp::Arith(Arith::Div | Arith::Rem)
                | WideIntOp::FromF64
                | WideIntOp::FromF32
                | WideIntOp::ToF64
                | WideIntOp::ToF32
        )
}

/// The runtime routines `op` calls.
pub(crate) fn helpers(op: Intrinsic, arch: Arch) -> &'static [Helper] {
    let Intrinsic::WideInt(op, signed) = op else {
        return &[];
    };

    if !supported(op, arch) {
        return &[];
    }

    match (op, signed) {
        (WideIntOp::Arith(Arith::Div), true) => &[Helper::Divti3],
        (WideIntOp::Arith(Arith::Div), false) => &[Helper::Udivti3],
        (WideIntOp::Arith(Arith::Rem), true) => &[Helper::Modti3],
        (WideIntOp::Arith(Arith::Rem), false) => &[Helper::Umodti3],
        (WideIntOp::FromF64 | WideIntOp::FromF32, true) => &[Helper::Fixdfti],
        (WideIntOp::FromF64 | WideIntOp::FromF32, false) => &[Helper::Fixunsdfti],
        (WideIntOp::ToF64, true) => &[Helper::Floattidf],
        (WideIntOp::ToF64, false) => &[Helper::Floatuntidf],
        (WideIntOp::ToF32, true) => &[Helper::Floattisf],
        (WideIntOp::ToF32, false) => &[Helper::Floatuntisf],
        _ => &[],
    }
}

impl Cx<'_, '_> {
    /// The 128-bit constant with halves `lo` and `hi`.
    fn const128(&mut self, lo: u64, hi: u64) -> Value {
        let lo = self.b.ins().iconst(types::I64, lo as i64);
        let hi = self.b.ins().iconst(types::I64, hi as i64);

        self.b.ins().iconcat(lo, hi)
    }

    /// Whether the unsigned product of `a` and `b` needs more than 128 bits: both high halves
    /// are set, or a cross product, or the sum of the pieces that land in the high half, carries.
    fn umul_overflows(&mut self, a: Value, b: Value) -> Value {
        let (al, ah) = self.b.ins().isplit(a);
        let (bl, bh) = self.b.ins().isplit(b);
        let a_high = self.b.ins().icmp_imm_s(IntCC::NotEqual, ah, 0);
        let b_high = self.b.ins().icmp_imm_s(IntCC::NotEqual, bh, 0);
        let both = self.b.ins().band(a_high, b_high);
        let (cross_a, over_a) = self.b.ins().umul_overflow(ah, bl);
        let (cross_b, over_b) = self.b.ins().umul_overflow(al, bh);
        let (cross, over_cross) = self.b.ins().uadd_overflow(cross_a, cross_b);
        let carry = self.b.ins().umulhi(al, bl);
        let (_, over_carry) = self.b.ins().uadd_overflow(cross, carry);
        let mut over = self.b.ins().bor(both, over_a);

        for flag in [over_b, over_cross, over_carry] {
            over = self.b.ins().bor(over, flag);
        }

        over
    }

    /// Whether the signed product of `a` and `b` does not fit: the product of their magnitudes
    /// needs more than 128 bits, or exceeds what the result's sign allows (`2^127 - 1`, or
    /// `2^127` when negative).
    fn smul_overflows(&mut self, a: Value, b: Value) -> Value {
        let a_negative = self.b.ins().icmp_imm_s(IntCC::SignedLessThan, a, 0);
        let b_negative = self.b.ins().icmp_imm_s(IntCC::SignedLessThan, b, 0);
        let negative = self.b.ins().bxor(a_negative, b_negative);
        let minus_a = self.b.ins().ineg(a);
        let minus_b = self.b.ins().ineg(b);
        let a_magnitude = self.b.ins().select(a_negative, minus_a, a);
        let b_magnitude = self.b.ins().select(b_negative, minus_b, b);
        let too_wide = self.umul_overflows(a_magnitude, b_magnitude);
        let magnitude = self.b.ins().imul(a_magnitude, b_magnitude);
        let limit = self.const128(0, 1 << 63);
        let past_positive = self
            .b
            .ins()
            .icmp(IntCC::UnsignedGreaterThanOrEqual, magnitude, limit);
        let past_negative = self
            .b
            .ins()
            .icmp(IntCC::UnsignedGreaterThan, magnitude, limit);
        let past = self.b.ins().select(negative, past_negative, past_positive);

        self.b.ins().bor(too_wide, past)
    }

    /// `x` as `s128` or `u128`, toward zero, saturating, `NaN` giving 0. The runtime's routine
    /// converts the values in range; the others never reach it.
    fn float_to_wide(&mut self, x: Value, signed: bool) -> Value {
        // The smallest value that saturates downward (for `u128` anything that truncates to a
        // negative number) and the smallest that saturates upward.
        let (down, up) = if signed {
            (-(2f64.powi(127)), 2f64.powi(127))
        } else {
            (-1.0, 2f64.powi(128))
        };
        let down = self.b.ins().f64const(down);
        let up = self.b.ins().f64const(up);
        let nan = self.b.ins().fcmp(FloatCC::Unordered, x, x);
        let below = self.b.ins().fcmp(FloatCC::LessThanOrEqual, x, down);
        let above = self.b.ins().fcmp(FloatCC::GreaterThanOrEqual, x, up);
        let special = self.b.ins().bor(below, above);
        let special = self.b.ins().bor(special, nan);
        let zero = self.b.ins().f64const(0.0);
        let safe = self.b.ins().select(special, zero, x);
        let (helper, min, max) = if signed {
            (
                Helper::Fixdfti,
                self.const128(0, 1 << 63),
                self.const128(u64::MAX, u64::MAX >> 1),
            )
        } else {
            (
                Helper::Fixunsdfti,
                self.const128(0, 0),
                self.const128(u64::MAX, u64::MAX),
            )
        };
        let converted = self.call_helper(helper, &[safe])[0];
        let r = self.b.ins().select(above, max, converted);
        let r = self.b.ins().select(below, min, r);
        let zero = self.const128(0, 0);

        self.b.ins().select(nan, zero, r)
    }

    /// `WideInt(op, signed)`: the operands that are 128-bit integers are addresses.
    pub(crate) fn wide_int(&mut self, op: WideIntOp, signed: bool, args: &[Val]) -> R<Vec<Value>> {
        if !supported(op, self.sh.arch) {
            return Err(self.unsupported(
                "`s128` and `u128` division and float conversions on a target without the runtime routines",
            ));
        }

        let flags = MemFlagsData::new();
        let load = |cx: &mut Self, i: usize| -> R<Value> {
            let p = cx.get_i64(args[i])?;

            Ok(cx.b.ins().load(types::I128, flags, p, 0))
        };
        let store = |cx: &mut Self, v: Value| -> R<Vec<Value>> {
            let p = cx.get_i64(args[0])?;

            cx.b.ins().store(flags, v, p, 0);
            Ok(Vec::new())
        };

        match op {
            WideIntOp::Arith(kind) => {
                let (x, y) = (load(self, 1)?, load(self, 2)?);
                let r = match kind {
                    Arith::Add => self.b.ins().iadd(x, y),
                    Arith::Sub => self.b.ins().isub(x, y),
                    Arith::Mul => self.b.ins().imul(x, y),
                    Arith::And => self.b.ins().band(x, y),
                    Arith::Or => self.b.ins().bor(x, y),
                    Arith::Xor => self.b.ins().bxor(x, y),
                    Arith::Div | Arith::Rem if !signed => {
                        let helper = if kind == Arith::Div {
                            Helper::Udivti3
                        } else {
                            Helper::Umodti3
                        };

                        self.call_helper(helper, &[x, y])[0]
                    }
                    Arith::Div | Arith::Rem => {
                        // `MIN / -1` wraps: divide by 1 and negate, so the routine never sees it.
                        let all = self.const128(u64::MAX, u64::MAX);
                        let one = self.const128(1, 0);
                        let by_minus_one = self.b.ins().icmp(IntCC::Equal, y, all);
                        let safe = self.b.ins().select(by_minus_one, one, y);
                        let (helper, wrapped) = if kind == Arith::Div {
                            (Helper::Divti3, self.b.ins().ineg(x))
                        } else {
                            (Helper::Modti3, self.const128(0, 0))
                        };
                        let quotient = self.call_helper(helper, &[x, safe])[0];

                        self.b.ins().select(by_minus_one, wrapped, quotient)
                    }
                };

                store(self, r)
            }
            WideIntOp::Shl | WideIntOp::Shr => {
                let x = load(self, 1)?;
                let n = self.get_i64(args[2])?;
                // A shift by 128 or more moves every bit out; the machine's would wrap around.
                let past = self.b.ins().icmp_imm_u(IntCC::UnsignedGreaterThan, n, 127);
                let r = if op == WideIntOp::Shr && signed {
                    let max = self.b.ins().iconst(types::I64, 127);
                    let amount = self.b.ins().select(past, max, n);

                    self.b.ins().sshr(x, amount)
                } else {
                    let shifted = if op == WideIntOp::Shl {
                        self.b.ins().ishl(x, n)
                    } else {
                        self.b.ins().ushr(x, n)
                    };
                    let zero = self.const128(0, 0);

                    self.b.ins().select(past, zero, shifted)
                };

                store(self, r)
            }
            WideIntOp::Neg => {
                let x = load(self, 1)?;
                let r = self.b.ins().ineg(x);

                store(self, r)
            }
            WideIntOp::Not => {
                let x = load(self, 1)?;
                let r = self.b.ins().bnot(x);

                store(self, r)
            }
            WideIntOp::Cmp(cmp) => {
                let (x, y) = (load(self, 0)?, load(self, 1)?);

                Ok(vec![self.b.ins().icmp(int_cc(cmp)?, x, y)])
            }
            WideIntOp::Overflows(kind) => {
                let (x, y) = (load(self, 0)?, load(self, 1)?);

                Ok(vec![match (kind, signed) {
                    (Arith::Add, true) => self.b.ins().sadd_overflow(x, y).1,
                    (Arith::Add, false) => self.b.ins().uadd_overflow(x, y).1,
                    (Arith::Sub, true) => self.b.ins().ssub_overflow(x, y).1,
                    (Arith::Sub, false) => self.b.ins().usub_overflow(x, y).1,
                    (Arith::Mul, true) => self.smul_overflows(x, y),
                    (Arith::Mul, false) => self.umul_overflows(x, y),
                    _ => {
                        return Err(
                            "overflow check of a 128-bit operation that cannot overflow".into()
                        );
                    }
                }])
            }
            WideIntOp::FromS64 | WideIntOp::FromU64 => {
                let v = self.get_i64(args[1])?;
                let r = if op == WideIntOp::FromS64 {
                    self.b.ins().sextend(types::I128, v)
                } else {
                    self.b.ins().uextend(types::I128, v)
                };

                store(self, r)
            }
            WideIntOp::ToI64 => {
                let x = load(self, 0)?;

                Ok(vec![self.b.ins().ireduce(types::I64, x)])
            }
            WideIntOp::FromF64 | WideIntOp::FromF32 => {
                let x = self.get(args[1])?;
                // Widening a `float32` is exact, so one routine serves both.
                let x = if self.b.func.dfg.value_type(x) == types::F32 {
                    self.b.ins().fpromote(types::F64, x)
                } else {
                    x
                };
                let r = self.float_to_wide(x, signed);

                store(self, r)
            }
            WideIntOp::ToF64 | WideIntOp::ToF32 => {
                let x = load(self, 0)?;
                let helper = match (op, signed) {
                    (WideIntOp::ToF64, true) => Helper::Floattidf,
                    (WideIntOp::ToF64, false) => Helper::Floatuntidf,
                    (_, true) => Helper::Floattisf,
                    (_, false) => Helper::Floatuntisf,
                };

                Ok(self.call_helper(helper, &[x]))
            }
        }
    }
}
