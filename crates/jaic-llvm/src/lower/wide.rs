//! Lowering the scalars kept in memory: `float16`, `float128`, x87 `long double`, `s128` and
//! `u128` operations on their addresses.
use inkwell::types::IntType;
use inkwell::values::{BasicValueEnum, IntValue, PointerValue};
use inkwell::{FloatPredicate, IntPredicate};
use jaic::ir::{CmpOp, Ty, WideArith, WideFloat, WideIntArith, WideIntOp, WideOp};

use super::{Backend, R};

impl<'ctx> Backend<'ctx, '_> {
    /// Float operations: native `half` / `x86_fp80` / `fp128` arithmetic on values in memory.
    /// `build_float_cast` extends or truncates, whichever the two widths call for.
    pub(super) fn wide(
        &self,
        op: WideOp,
        fmt: WideFloat,
        args: &[BasicValueEnum<'ctx>],
    ) -> R<Vec<BasicValueEnum<'ctx>>> {
        let b = &self.builder;
        let ft = self.wide_ty(fmt);
        let ptr = |i: usize| -> R<PointerValue<'ctx>> {
            Ok(self.coerce(args[i], Ty::Ptr)?.into_pointer_value())
        };
        let load = |i: usize| -> R<inkwell::values::FloatValue<'ctx>> {
            Ok(b.build_load(ft, ptr(i)?, "")?.into_float_value())
        };
        let store = |v: inkwell::values::FloatValue<'ctx>| -> R<Vec<BasicValueEnum<'ctx>>> {
            b.build_store(ptr(0)?, v)?;
            Ok(Vec::new())
        };
        let scalar = |i: usize, ty: Ty| -> R<inkwell::values::FloatValue<'ctx>> {
            Ok(self.coerce(args[i], ty)?.into_float_value())
        };

        match op {
            WideOp::Arith(kind) => {
                let (x, y) = (load(1)?, load(2)?);

                store(match kind {
                    WideArith::Add => b.build_float_add(x, y, "")?,
                    WideArith::Sub => b.build_float_sub(x, y, "")?,
                    WideArith::Mul => b.build_float_mul(x, y, "")?,
                    WideArith::Div => b.build_float_div(x, y, "")?,
                })
            }
            WideOp::Neg => store(b.build_float_neg(load(1)?, "")?),
            WideOp::Cmp(cmp) => {
                let pred = match cmp {
                    CmpOp::FEq => FloatPredicate::OEQ,
                    CmpOp::FNe => FloatPredicate::UNE,
                    CmpOp::FLt => FloatPredicate::OLT,
                    CmpOp::FLe => FloatPredicate::OLE,
                    CmpOp::FGt => FloatPredicate::OGT,
                    CmpOp::FGe => FloatPredicate::OGE,
                    _ => return Err("integer comparison on a long double".into()),
                };
                let r = b.build_float_compare(pred, load(0)?, load(1)?, "")?;

                Ok(vec![
                    b.build_int_z_extend(r, self.ctx.i8_type(), "")?.into(),
                ])
            }
            WideOp::FromF64 => store(b.build_float_cast(scalar(1, Ty::F64)?, ft, "")?),
            WideOp::FromF32 => store(b.build_float_cast(scalar(1, Ty::F32)?, ft, "")?),
            WideOp::FromS64 => {
                let v = self.i64_of(self.as_int(args[1])?)?;
                store(b.build_signed_int_to_float(v, ft, "")?)
            }
            WideOp::FromU64 => {
                let v = self.i64_of(self.as_int(args[1])?)?;
                store(b.build_unsigned_int_to_float(v, ft, "")?)
            }
            WideOp::ToF64 => Ok(vec![
                b.build_float_cast(load(0)?, self.ctx.f64_type(), "")?
                    .into(),
            ]),
            WideOp::ToF32 => Ok(vec![
                b.build_float_cast(load(0)?, self.ctx.f32_type(), "")?
                    .into(),
            ]),
            WideOp::ToF16 => {
                let v = b.build_float_cast(load(1)?, self.ctx.f16_type(), "")?;

                b.build_store(ptr(0)?, v)?;
                Ok(Vec::new())
            }
            WideOp::ToS64 | WideOp::ToU64 => {
                let v = self.wide_float_to_int(
                    load(0)?.into(),
                    self.ctx.i64_type(),
                    op == WideOp::ToS64,
                )?;

                Ok(vec![v.into()])
            }
            WideOp::FromS128 | WideOp::FromU128 => {
                let v = b
                    .build_load(self.ctx.i128_type(), ptr(1)?, "")?
                    .into_int_value();

                store(if op == WideOp::FromS128 {
                    b.build_signed_int_to_float(v, ft, "")?
                } else {
                    b.build_unsigned_int_to_float(v, ft, "")?
                })
            }
            WideOp::ToS128 | WideOp::ToU128 => {
                let v = self.wide_float_to_int(
                    load(1)?.into(),
                    self.ctx.i128_type(),
                    op == WideOp::ToS128,
                )?;

                b.build_store(ptr(0)?, v)?;
                Ok(Vec::new())
            }
        }
    }

    /// `x` toward zero as an integer of type `int`, saturating, NaN as 0 (the interpreter's rule).
    /// A plain `fptosi` is poison when the value does not fit, and the x87 unit answers the
    /// integer indefinite.
    fn wide_float_to_int(
        &self,
        x: BasicValueEnum<'ctx>,
        int: IntType<'ctx>,
        signed: bool,
    ) -> R<IntValue<'ctx>> {
        let name = if signed {
            "llvm.fptosi.sat"
        } else {
            "llvm.fptoui.sat"
        };

        Ok(self
            .call_intrinsic(name, &[int.into(), x.get_type()], &[x.into()])?
            .ok_or("float conversion produced no value")?
            .into_int_value())
    }

    /// `s128` (`signed`) and `u128` operations on values in memory; see `ir::WideIntOp`.
    pub(super) fn wide_int(
        &self,
        op: WideIntOp,
        signed: bool,
        args: &[BasicValueEnum<'ctx>],
    ) -> R<Vec<BasicValueEnum<'ctx>>> {
        let b = &self.builder;
        let it = self.ctx.i128_type();
        let ptr = |i: usize| -> R<PointerValue<'ctx>> {
            Ok(self.coerce(args[i], Ty::Ptr)?.into_pointer_value())
        };
        let load =
            |i: usize| -> R<IntValue<'ctx>> { Ok(b.build_load(it, ptr(i)?, "")?.into_int_value()) };
        let store = |v: IntValue<'ctx>| -> R<Vec<BasicValueEnum<'ctx>>> {
            b.build_store(ptr(0)?, v)?;
            Ok(Vec::new())
        };
        let byte = |v: IntValue<'ctx>| -> R<Vec<BasicValueEnum<'ctx>>> {
            Ok(vec![
                b.build_int_z_extend(v, self.ctx.i8_type(), "")?.into(),
            ])
        };
        let amount = |i: usize| -> R<IntValue<'ctx>> {
            let n = self.i64_of(self.as_int(args[i])?)?;
            Ok(b.build_int_z_extend(n, it, "")?)
        };
        let zero = it.const_zero();

        match op {
            WideIntOp::Arith(kind) => {
                let (x, y) = (load(1)?, load(2)?);

                store(match kind {
                    WideIntArith::Add => b.build_int_add(x, y, "")?,
                    WideIntArith::Sub => b.build_int_sub(x, y, "")?,
                    WideIntArith::Mul => b.build_int_mul(x, y, "")?,
                    WideIntArith::And => b.build_and(x, y, "")?,
                    WideIntArith::Or => b.build_or(x, y, "")?,
                    WideIntArith::Xor => b.build_xor(x, y, "")?,
                    WideIntArith::Div | WideIntArith::Rem if !signed => {
                        if kind == WideIntArith::Div {
                            b.build_int_unsigned_div(x, y, "")?
                        } else {
                            b.build_int_unsigned_rem(x, y, "")?
                        }
                    }
                    WideIntArith::Div | WideIntArith::Rem => {
                        // `MIN / -1` wraps instead of trapping: divide by 1 and negate.
                        let minus_one = it.const_all_ones();
                        let by_minus_one =
                            b.build_int_compare(IntPredicate::EQ, y, minus_one, "")?;
                        let safe = b
                            .build_select(by_minus_one, it.const_int(1, false), y, "")?
                            .into_int_value();
                        let (quotient, wrapped) = if kind == WideIntArith::Div {
                            (
                                b.build_int_signed_div(x, safe, "")?,
                                b.build_int_sub(zero, x, "")?,
                            )
                        } else {
                            (b.build_int_signed_rem(x, safe, "")?, zero)
                        };

                        b.build_select(by_minus_one, wrapped, quotient, "")?
                            .into_int_value()
                    }
                })
            }
            WideIntOp::Shl | WideIntOp::Shr => {
                let (x, n) = (load(1)?, amount(2)?);
                let limit = it.const_int(127, false);
                let past = b.build_int_compare(IntPredicate::UGT, n, limit, "")?;
                let clamped = b.build_select(past, limit, n, "")?.into_int_value();

                if op == WideIntOp::Shr && signed {
                    store(b.build_right_shift(x, clamped, true, "")?)
                } else {
                    let shifted = if op == WideIntOp::Shl {
                        b.build_left_shift(x, clamped, "")?
                    } else {
                        b.build_right_shift(x, clamped, false, "")?
                    };

                    store(b.build_select(past, zero, shifted, "")?.into_int_value())
                }
            }
            WideIntOp::Neg => store(b.build_int_sub(zero, load(1)?, "")?),
            WideIntOp::Not => store(b.build_not(load(1)?, "")?),
            WideIntOp::Cmp(cmp) => {
                let pred = match cmp {
                    CmpOp::Eq => IntPredicate::EQ,
                    CmpOp::Ne => IntPredicate::NE,
                    CmpOp::SLt => IntPredicate::SLT,
                    CmpOp::SLe => IntPredicate::SLE,
                    CmpOp::SGt => IntPredicate::SGT,
                    CmpOp::SGe => IntPredicate::SGE,
                    CmpOp::ULt => IntPredicate::ULT,
                    CmpOp::ULe => IntPredicate::ULE,
                    CmpOp::UGt => IntPredicate::UGT,
                    CmpOp::UGe => IntPredicate::UGE,
                    _ => return Err("float comparison on a 128-bit integer".into()),
                };

                byte(b.build_int_compare(pred, load(0)?, load(1)?, "")?)
            }
            WideIntOp::Overflows(kind) => {
                let name = match (kind, signed) {
                    (WideIntArith::Add, true) => "llvm.sadd.with.overflow",
                    (WideIntArith::Add, false) => "llvm.uadd.with.overflow",
                    (WideIntArith::Sub, true) => "llvm.ssub.with.overflow",
                    (WideIntArith::Sub, false) => "llvm.usub.with.overflow",
                    (WideIntArith::Mul, true) => "llvm.smul.with.overflow",
                    (WideIntArith::Mul, false) => "llvm.umul.with.overflow",
                    _ => {
                        return Err(
                            "overflow check of a 128-bit operation that cannot overflow".into()
                        );
                    }
                };
                let pair = self
                    .call_intrinsic(name, &[it.into()], &[load(0)?.into(), load(1)?.into()])?
                    .ok_or("overflow check produced no value")?
                    .into_struct_value();
                let flag = b.build_extract_value(pair, 1, "")?.into_int_value();

                byte(flag)
            }
            WideIntOp::FromS64 | WideIntOp::FromU64 => {
                let v = self.i64_of(self.as_int(args[1])?)?;

                store(if op == WideIntOp::FromS64 {
                    b.build_int_s_extend(v, it, "")?
                } else {
                    b.build_int_z_extend(v, it, "")?
                })
            }
            WideIntOp::ToI64 => Ok(vec![
                b.build_int_truncate(load(0)?, self.ctx.i64_type(), "")?
                    .into(),
            ]),
            WideIntOp::FromF64 | WideIntOp::FromF32 => {
                let ty = if op == WideIntOp::FromF64 {
                    Ty::F64
                } else {
                    Ty::F32
                };

                store(self.wide_float_to_int(
                    self.coerce(args[1], ty)?,
                    self.ctx.i128_type(),
                    signed,
                )?)
            }
            WideIntOp::ToF64 | WideIntOp::ToF32 => {
                let ft = if op == WideIntOp::ToF64 {
                    self.ctx.f64_type()
                } else {
                    self.ctx.f32_type()
                };
                let v = load(0)?;

                Ok(vec![if signed {
                    b.build_signed_int_to_float(v, ft, "")?.into()
                } else {
                    b.build_unsigned_int_to_float(v, ft, "")?.into()
                }])
            }
        }
    }
}
