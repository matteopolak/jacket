//! Conversions into and out of the scalars kept in memory: casts, the implicit conversions and
//! their costs, `cast,force` between a float and its bits, and the range check of a cast between
//! integers when one is `s128` or `u128`.
use super::{Wide, bytes_value, const_bytes};
use crate::diagnostics::Code;
use crate::int128;
use crate::ir::{self, CmpOp, ConvOp, Ty, Val, WideFloat, WideIntOp, WideOp};
use crate::sema::convert::Conversion;
use crate::sema::lower::{FnCtx, Operand, Origin};
use crate::sema::{Compiler, Result, Span, TypeId, TypeState, Value, err};
use crate::types::TypeKind;
use crate::wide_float;

impl Compiler {
    /// `cast(to) op` (and implicit conversions) when either side is a scalar kept in memory. `None`
    /// when neither is.
    pub(in crate::sema) fn wide_cast(
        &mut self,
        f: &mut FnCtx,
        op: Operand,
        to: TypeId,
        span: Span,
    ) -> Result<Option<Operand>> {
        let from = op.ty();
        let (from_wide, to_wide) = (self.ty.wide(from), self.ty.wide(to));

        if from_wide.is_none() && to_wide.is_none() {
            return Ok(None);
        }

        if let Operand::Const {
            value, ..
        } = &op
            && let Some(value) = self.wide_fold_cast(value, (from, from_wide), (to, to_wide))
        {
            return Ok(Some(Operand::Const {
                ty: to,
                value,
                untyped: false,
                origin: Origin::Computed,
            }));
        }

        let number = |c: &Self, t: TypeId| {
            let r = c.ty.types.repr(t);
            c.ty.types.is_integer(r) || c.ty.types.is_float(r) || c.ty.wide(r).is_some()
        };

        if !number(self, from) || !number(self, to) {
            // Anything else (`cast,force` to bytes...) is the general cast's business.
            return Ok(None);
        }

        let op = self.settle_untyped(op, Some(to));
        let from = op.ty();
        let from_wide = self.ty.wide(from);
        let (_, v) = self.rvalue(f, op, span)?;
        let val = match (from_wide, to_wide) {
            (Some(a), Some(b)) if a == b => v,
            (Some(Wide::Int(_)), Some(Wide::Int(_))) => {
                // `s128` and `u128` share their bits.
                v
            }
            (Some(Wide::Float(WideFloat::Binary16)), Some(Wide::Float(b))) => {
                // Exact through `float32`, which holds every `float16`.
                let x = self.half_to_f32(f, v, span)?;
                let dst = Self::float_slot(f, b);

                self.wide_float_op(f, (WideOp::FromF32, b), vec![dst, x], &[], span)?;
                dst
            }
            (Some(Wide::Float(a)), Some(Wide::Float(WideFloat::Binary16))) => {
                let dst = Self::float_slot(f, WideFloat::Binary16);
                let op = (WideOp::ToF16, a);

                self.wide_float_op(f, op, vec![dst, v], &[], span)?;
                dst
            }
            (Some(Wide::Float(a)), Some(Wide::Float(b))) => {
                return err(
                    Code::UnsupportedOperation,
                    span,
                    format!(
                        "cannot convert {} to {} ({a:?} and {b:?} formats); convert through float64",
                        self.ty.types.name(from),
                        self.ty.types.name(to)
                    ),
                );
            }
            (Some(Wide::Int(signed)), Some(Wide::Float(fmt))) => {
                let dst = Self::float_slot(f, fmt);
                let op = if signed {
                    WideOp::FromS128
                } else {
                    WideOp::FromU128
                };

                self.wide_float_op(f, (op, fmt), vec![dst, v], &[], span)?;
                dst
            }
            (Some(Wide::Float(WideFloat::Binary16)), Some(Wide::Int(signed))) => {
                // Exact through `float32`, which holds every `float16`.
                let x = self.half_to_f32(f, v, span)?;
                let dst = Self::wide_slot(f);

                self.wide_int_op(f, (WideIntOp::FromF32, signed), vec![dst, x], &[], span)?;
                dst
            }
            (Some(Wide::Float(fmt)), Some(Wide::Int(signed))) => {
                let dst = Self::wide_slot(f);
                let op = if signed {
                    WideOp::ToS128
                } else {
                    WideOp::ToU128
                };

                self.wide_float_op(f, (op, fmt), vec![dst, v], &[], span)?;
                dst
            }
            (None, Some(Wide::Float(fmt))) => {
                let dst = Self::float_slot(f, fmt);
                let (wop, v) = self.ty.wide_source(f, from, v);

                self.wide_float_op(f, (wop, fmt), vec![dst, v], &[], span)?;
                dst
            }
            (Some(Wide::Float(fmt)), None) => self.wide_to_scalar(f, fmt, v, to, span)?,
            (None, Some(Wide::Int(signed))) => {
                let dst = Self::wide_slot(f);
                let r = self.ty.types.repr(from);

                if self.ty.types.is_float(r) {
                    let op = if r == TypeId::F32 {
                        WideIntOp::FromF32
                    } else {
                        WideIntOp::FromF64
                    };

                    self.wide_int_op(f, (op, signed), vec![dst, v], &[], span)?;
                } else {
                    let (wide, source_signed) = self.ty.widen_to_i64(f, from, v);
                    let op = if source_signed {
                        WideIntOp::FromS64
                    } else {
                        WideIntOp::FromU64
                    };

                    self.wide_int_op(f, (op, signed), vec![dst, wide], &[], span)?;
                }

                dst
            }
            (Some(Wide::Int(signed)), None) => {
                let r = self.ty.types.repr(to);

                if self.ty.types.is_float(r) {
                    let (op, t) = if r == TypeId::F32 {
                        (WideIntOp::ToF32, Ty::F32)
                    } else {
                        (WideIntOp::ToF64, Ty::F64)
                    };

                    self.wide_int_op(f, (op, signed), vec![v], &[t], span)?
                        .expect("a conversion result")
                } else {
                    let low = self
                        .wide_int_op(f, (WideIntOp::ToI64, signed), vec![v], &[Ty::I64], span)?
                        .expect("a conversion result");
                    let (bits, _) = self.ty.types.int_info(r).expect("an integer target");
                    let t = Ty::int(u64::from(bits) / 8);

                    if t == Ty::I64 {
                        low
                    } else {
                        f.b.conv(ConvOp::Trunc, Ty::I64, t, low)
                    }
                }
            }
            (None, None) => unreachable!("checked above"),
        };

        Ok(Some(Operand::Value {
            ty: to,
            val,
        }))
    }

    /// `cast,force` between a float kept in memory and an integer of the same size (`float16`
    /// and `u16`, `float128` and `u128`): the same bits. `None` for any other pair.
    pub(in crate::sema) fn wide_reinterpret(
        &mut self,
        f: &mut FnCtx,
        op: Operand,
        to: TypeId,
        span: Span,
    ) -> Result<Option<Operand>> {
        let from = op.ty();
        let (from_wide, to_wide) = (self.ty.wide(from), self.ty.wide(to));
        let integer = |c: &Self, t: TypeId, wide: Option<Wide>| {
            matches!(wide, Some(Wide::Int(_)))
                || (wide.is_none() && c.ty.types.is_integer(c.ty.types.repr(t)))
        };
        let float_and_int = (matches!(from_wide, Some(Wide::Float(_)))
            && integer(self, to, to_wide))
            || (matches!(to_wide, Some(Wide::Float(_))) && integer(self, from, from_wide));

        if !float_and_int {
            return Ok(None);
        }

        // Both are scalars, whose sizes are known without a layout.
        let size = self.ty.types.size_of(self.ty.types.repr(to));

        if self.ty.types.size_of(self.ty.types.repr(from)) != size {
            return Ok(None);
        }

        if let Operand::Const {
            value, ..
        } = &op
        {
            let value = match (value, to_wide) {
                (Value::Bytes(_), Some(_)) => value.clone(),
                // The integer's bytes as the target stores them.
                (Value::Int(i), Some(_)) if self.big_endian() => {
                    bytes_value(&i.to_be_bytes()[16 - size as usize..])
                }
                (Value::Int(i), Some(_)) => bytes_value(&i.to_le_bytes()[..size as usize]),
                (Value::Bytes(_), None) => {
                    let (bits, signed) = self.ty.types.int_info(to).expect("an integer target");
                    let bytes = const_bytes(value).expect("a wide constant");
                    let raw = if self.big_endian() {
                        u128::from_be_bytes(bytes) >> (8 * (16 - size))
                    } else {
                        u128::from_le_bytes(bytes)
                    };

                    Value::Int(crate::int_arith::wrap(raw as i128, bits, signed))
                }
                _ => return Ok(None),
            };

            return Ok(Some(Operand::Const {
                ty: to,
                value,
                untyped: false,
                origin: Origin::Computed,
            }));
        }

        let (_, v) = self.rvalue(f, op, span)?;
        let val = match (from_wide, to_wide) {
            // Both in memory: the same bytes, read as the other type.
            (Some(_), Some(_)) => v,
            (Some(_), None) => f.b.load(Ty::int(size), v),
            (None, _) => {
                let slot = f.b.alloca(size, size);

                f.b.store(Ty::int(size), slot, v);
                slot
            }
        };

        Ok(Some(Operand::Value {
            ty: to,
            val,
        }))
    }

    /// The typed float constant `value` of type `from` in the type it is computed in beside one of
    /// type `other`, when `from` is `float16` and `other` a wider float; the same as for variables.
    pub(in crate::sema) fn float16_beside(
        &self,
        (from, value): (TypeId, &Value),
        other: TypeId,
    ) -> Option<Operand> {
        let wider = self.ty.types.repr(other);

        if self.ty.types.repr(from) != TypeId::F16
            || !matches!(wider, TypeId::F32 | TypeId::F64 | TypeId::F128)
        {
            return None;
        }

        let value = self.wide_fold_cast(
            value,
            (from, self.ty.wide(from)),
            (other, self.ty.wide(other)),
        )?;

        Some(Operand::Const {
            ty: other,
            value,
            untyped: false,
            origin: Origin::Computed,
        })
    }

    /// Fold a cast of constant `value` from `from` to `to` when either is wide.
    fn wide_fold_cast(
        &self,
        value: &Value,
        (from, from_wide): (TypeId, Option<Wide>),
        (to, to_wide): (TypeId, Option<Wide>),
    ) -> Option<Value> {
        match (from_wide, to_wide) {
            (Some(a), Some(b)) if a == b => Some(value.clone()),
            (None, Some(Wide::Float(fmt))) => self.wide_const(fmt, value),
            (Some(Wide::Float(fmt)), None) if self.ty.types.is_float(to) => {
                // Rounded once, straight to the target's precision.
                let b = self.float_bytes(fmt, value)?;

                Some(Value::float(if self.ty.types.repr(to) == TypeId::F32 {
                    f64::from(wide_float::to_f32(fmt, &b))
                } else {
                    wide_float::to_f64(fmt, &b)
                }))
            }
            // The conversions `wide_cast` emits: `float16` to the others, `float128` to `float16`.
            (Some(Wide::Float(a)), Some(Wide::Float(b)))
                if a == WideFloat::Binary16
                    || (a == WideFloat::Binary128 && b == WideFloat::Binary16) =>
            {
                Some(self.float_value(b, wide_float::convert(a, b, &self.float_bytes(a, value)?)))
            }
            (Some(Wide::Float(fmt)), None) if self.ty.types.is_integer(to) => {
                let (bits, signed) = self.ty.types.int_info(to)?;
                let b = self.float_bytes(fmt, value)?;
                let v = if signed {
                    i128::from(wide_float::to_i64(fmt, &b))
                } else {
                    i128::from(wide_float::to_u64(fmt, &b))
                };

                Some(Value::Int(crate::int_arith::wrap(v, bits, signed)))
            }
            (None, Some(Wide::Int(signed))) => match value {
                Value::Float(x, _) => Some(self.wide_int_value(int128::from_f64(signed, *x))),
                Value::Int(i) => Some(self.wide_int_value(*i as u128)),
                _ => None,
            },
            (Some(Wide::Int(signed)), None) => {
                let bits = self.wide_int_bits(value)?;

                if self.ty.types.is_float(to) {
                    return Some(if self.ty.types.repr(to) == TypeId::F32 {
                        Value::float(f64::from(int128::to_f32(signed, bits)))
                    } else {
                        Value::float(int128::to_f64(signed, bits))
                    });
                }

                // The low bits, as a cast to a narrower integer keeps them.
                let (width, target_signed) = self.ty.types.int_info(to)?;

                Some(Value::Int(crate::int_arith::wrap(
                    bits as i128,
                    width,
                    target_signed,
                )))
            }
            (Some(Wide::Int(_)), Some(Wide::Int(_))) => self
                .wide_int_bits(value)
                .map(|bits| self.wide_int_value(bits)),
            (Some(Wide::Int(signed)), Some(Wide::Float(fmt))) => {
                let bits = self.wide_int_bits(value)?;

                Some(self.float_value(
                    fmt,
                    if signed {
                        wide_float::from_i128(fmt, bits as i128)
                    } else {
                        wide_float::from_u128(fmt, bits)
                    },
                ))
            }
            (Some(Wide::Float(fmt)), Some(Wide::Int(signed))) => {
                let b = self.float_bytes(fmt, value)?;

                Some(self.wide_int_value(if signed {
                    wide_float::to_i128(fmt, &b) as u128
                } else {
                    wide_float::to_u128(fmt, &b)
                }))
            }
            _ => {
                let _ = from;
                None
            }
        }
    }

    /// The implicit conversion into or out of a scalar kept in memory.
    ///
    /// - `s128`/`u128` take the integers every value of which they hold, as the narrower
    ///   integers widen: `s64` and `u64` into `s128`, unsigned ones into `u128`.
    /// - `float128` takes `float32`, `float64` and integers of up to 64 bits, which it holds
    ///   exactly. The x87 `long double` takes integers of up to 32 bits only, as `float64` does,
    ///   so code written for one target still compiles where it is `float64`.
    /// - `float16` goes to every wider float, and takes only integers of up to 8 bits.
    /// - Untyped literals convert to any of them.
    pub(in crate::sema) fn wide_conversion(
        &self,
        from: TypeId,
        untyped: bool,
        to: TypeId,
    ) -> Option<Conversion> {
        let (from_wide, to_wide) = (self.ty.wide(from), self.ty.wide(to));
        // An enum is not an integer without a cast, unless it is `#specified` loose.
        let int_info = self.ty.types.int_info(from).filter(|_| {
            !matches!(self.ty.types.kind(from), TypeKind::Enum(_))
                || self.ty.types.is_loose_enum(from)
        });

        match (from_wide, to_wide) {
            (Some(a), Some(b)) if a == b && self.ty.types.repr(from) == self.ty.types.repr(to) => {
                Some(Conversion::Exact)
            }
            (Some(Wide::Float(WideFloat::Binary16)), Some(Wide::Float(_))) => {
                Some(Conversion::Widen)
            }
            (Some(Wide::Float(WideFloat::Binary16)), None) if self.ty.types.is_float(to) => {
                Some(Conversion::Widen)
            }
            // After the narrower types, so an `s64` overload wins over an `s128` one for `f(1)`.
            (None, Some(Wide::Int(_))) if untyped && self.ty.types.is_integer(from) => {
                Some(Conversion::WideLiteral)
            }
            (None, Some(Wide::Int(signed))) => match int_info {
                Some((_, source_signed)) if source_signed == signed || !source_signed => {
                    Some(Conversion::Widen)
                }
                _ => None,
            },
            (None, Some(Wide::Float(_))) if untyped && self.ty.wide_peer(from) => {
                Some(Conversion::WideLiteral)
            }
            (None, Some(Wide::Float(fmt)))
                if fmt != WideFloat::Binary16 && self.ty.types.is_float(from) =>
            {
                Some(Conversion::Widen)
            }
            (None, Some(Wide::Float(fmt))) => {
                let limit = match fmt {
                    WideFloat::Binary128 | WideFloat::LongBinary128 => 64,
                    WideFloat::X87 => 32,
                    WideFloat::Binary16 => 8,
                };

                int_info
                    .is_some_and(|(bits, _)| bits <= limit)
                    .then_some(Conversion::IntToFloat)
            }
            _ => None,
        }
    }

    /// `Build_Options.cast_bounds_check` for a cast between integers when either is `s128` or
    /// `u128`: the value must fit the target. Returns the operand, evaluated; `None` when neither
    /// side is a 128-bit integer.
    pub(in crate::sema) fn wide_cast_check(
        &mut self,
        f: &mut FnCtx,
        op: Operand,
        to: TypeId,
        span: Span,
    ) -> Result<std::result::Result<Operand, Operand>> {
        let from = op.ty();
        let range = |c: &Self, t: TypeId| -> Option<(i128, u128, bool)> {
            if matches!(c.ty.types.kind(t), TypeKind::Enum(_)) {
                return None;
            }

            match c.ty.wide(t) {
                Some(Wide::Int(true)) => Some((i128::MIN, i128::MAX as u128, true)),
                Some(Wide::Int(false)) => Some((0, u128::MAX, false)),
                Some(Wide::Float(_)) => None,
                None => {
                    let (bits, signed) = c.ty.types.int_info(t)?;

                    Some(if signed {
                        (-(1i128 << (bits - 1)), (1u128 << (bits - 1)) - 1, true)
                    } else {
                        (0, (1u128 << bits) - 1, false)
                    })
                }
            }
        };
        let (Some((smin, smax, ssigned)), Some((tmin, tmax, tsigned))) =
            (range(self, from), range(self, to))
        else {
            return Ok(Err(op));
        };
        let from_wide = self.ty.wide(from);

        if from_wide.is_none() && self.ty.wide(to).is_none() {
            return Ok(Err(op));
        }

        if self.options.cast_bounds_check() == 0
            || f.type_only
            || op.is_const()
            || (tmin <= smin && smax <= tmax)
        {
            return Ok(Ok(op));
        }

        let (ty, x) = self.rvalue(f, op, span)?;
        // Compare in the source's type: a 128-bit source against 128-bit bounds, a narrower one
        // (only a signed one going to `u128` can fail) against zero.
        let bad = if let Some(Wide::Int(signed)) = from_wide {
            let mut bad = None;

            if tmin > smin {
                let min = self.wide_int_constant_slot(f, ty, tmin as u128, span)?;
                let below = self
                    .wide_int_op(
                        f,
                        (WideIntOp::Cmp(CmpOp::SLt), signed),
                        vec![x, min],
                        &[Ty::I8],
                        span,
                    )?
                    .expect("a comparison result");

                bad = Some(below);
            }

            if tmax < smax {
                let max = self.wide_int_constant_slot(f, ty, tmax, span)?;
                let over = if ssigned {
                    CmpOp::SGt
                } else {
                    CmpOp::UGt
                };
                let above = self
                    .wide_int_op(
                        f,
                        (WideIntOp::Cmp(over), signed),
                        vec![x, max],
                        &[Ty::I8],
                        span,
                    )?
                    .expect("a comparison result");

                bad = Some(match bad {
                    Some(below) => f.b.bin(ir::BinOp::Or, Ty::I8, below, above),
                    None => above,
                });
            }

            bad
        } else {
            let t = self.ir_ty(ty).expect("an integer source");
            let zero = f.b.iconst(t, 0);

            Some(f.b.cmp(CmpOp::SLt, t, x, zero))
        };

        if let Some(bad) = bad {
            let fail = f.b.new_block();
            let cont = f.b.new_block();

            f.b.check_branch(bad, fail, cont, ir::CheckKind::Cast);
            f.b.switch_to(fail);
            let value = match from_wide {
                Some(Wide::Int(signed)) => self
                    .wide_int_op(f, (WideIntOp::ToI64, signed), vec![x], &[Ty::I64], span)?
                    .expect("a conversion result"),
                _ => self.ty.widen_to_i64(f, ty, x).0,
            };
            let size = self.ty.types.size_of(self.ty.types.repr(to));
            let code = ir::cast_check_code(size, tsigned, ssigned);
            let code = f.b.iconst(Ty::I64, code);
            let fatal = self.options.cast_bounds_check() == 2;

            self.emit_check_failed(f, ir::CheckReason::CastOverflow, value, code, fatal, span)?;

            if fatal {
                f.b.terminate(ir::Term::Unreachable);
            } else {
                f.b.jump(cont);
            }

            f.b.switch_to(cont);
        }

        Ok(Ok(Operand::Value {
            ty,
            val: x,
        }))
    }

    /// The `float16` at `addr` as a `float32` register, which holds it exactly.
    fn half_to_f32(&mut self, f: &mut FnCtx, addr: Val, span: Span) -> Result<Val> {
        let op = (WideOp::ToF32, WideFloat::Binary16);

        Ok(self
            .wide_float_op(f, op, vec![addr], &[Ty::F32], span)?
            .expect("a conversion result"))
    }

    fn wide_to_scalar(
        &mut self,
        f: &mut FnCtx,
        fmt: WideFloat,
        addr: Val,
        to: TypeId,
        span: Span,
    ) -> Result<Val> {
        let r = self.ty.types.repr(to);

        if r == TypeId::F32 {
            return Ok(self
                .wide_float_op(f, (WideOp::ToF32, fmt), vec![addr], &[Ty::F32], span)?
                .expect("a conversion result"));
        }

        if fmt == WideFloat::Binary16 && !self.ty.types.is_float(r) {
            // Exact through `float32`, which holds every `float16`; then as a `float32` converts.
            let x = Operand::Value {
                ty: TypeId::F32,
                val: self.half_to_f32(f, addr, span)?,
            };
            let converted = self.scalar_convert(f, x, to, span)?;

            return Ok(self.rvalue(f, converted, span)?.1);
        }

        if self.ty.types.is_float(r) {
            return Ok(self
                .wide_float_op(f, (WideOp::ToF64, fmt), vec![addr], &[Ty::F64], span)?
                .expect("a conversion result"));
        }

        let (bits, signed) = self
            .ty
            .types
            .int_info(r)
            .expect("invariant: `wide_cast` admits only integer and float types");
        let op = if signed {
            WideOp::ToS64
        } else {
            WideOp::ToU64
        };
        let v = self
            .wide_float_op(f, (op, fmt), vec![addr], &[Ty::I64], span)?
            .expect("a conversion result");
        let t = Ty::int(bits as u64 / 8);

        Ok(if t == Ty::I64 {
            v
        } else {
            f.b.conv(ConvOp::Trunc, Ty::I64, t, v)
        })
    }
}

impl TypeState {
    /// Integer `v` of type `from` widened to an `I64` register, and whether it was signed.
    fn widen_to_i64(&mut self, f: &mut FnCtx, from: TypeId, v: Val) -> (Val, bool) {
        let r = self.types.repr(from);
        let (bits, signed) = self.types.int_info(r).unwrap_or((64, true));
        let t = Ty::int(u64::from(bits) / 8);
        let wide = match (t == Ty::I64, signed) {
            (true, _) => v,
            (false, true) => f.b.conv(ConvOp::SExt, t, Ty::I64, v),
            (false, false) => f.b.conv(ConvOp::ZExt, t, Ty::I64, v),
        };

        (wide, signed)
    }

    /// The conversion that brings scalar `v` of type `from` into a wide float, and its operand
    /// widened to what that conversion takes.
    fn wide_source(&mut self, f: &mut FnCtx, from: TypeId, v: Val) -> (WideOp, Val) {
        let r = self.types.repr(from);

        if r == TypeId::F32 {
            return (WideOp::FromF32, v);
        }

        if self.types.is_float(r) {
            return (WideOp::FromF64, v);
        }

        let (wide, signed) = self.widen_to_i64(f, from, v);
        let op = if signed {
            WideOp::FromS64
        } else {
            WideOp::FromU64
        };

        (op, wide)
    }

    /// Numbers (integer or float types) that convert to and from a wide float.
    fn wide_peer(&self, ty: TypeId) -> bool {
        let r = self.types.repr(ty);
        self.types.is_integer(r) || self.types.is_float(r)
    }
}
