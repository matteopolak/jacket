//! Constant folding of binary expressions.
use super::{Binary, high_bit, num};
use crate::ast::BinOp;
use crate::diagnostics::Code;
use crate::int_arith::{DivideByZero, IntOp, int_binop};
use crate::lexer::FloatConst;
use crate::sema::convert::complement_in;
use crate::sema::lower::{FnCtx, Operand, Origin};
use crate::sema::{Compiler, Diagnostic, Result, Span, TypeId, Value, err};
use crate::types::TypeKind;
use crate::wide_float::Arith;

impl Compiler {
    /// Folds an operation on two constants of which one has a 128-bit or wide float type.
    fn fold_wide(
        &mut self,
        f: &FnCtx,
        node: Binary<'_>,
        (lt, lv): (TypeId, &Value),
        (rt, rv): (TypeId, &Value),
    ) -> Result<Option<Operand>> {
        let folded = self
            .wide_fold(node.op, (lt, lv), (rt, rv))
            .map_err(|mut e| {
                e.span = node.b.span;
                e
            })?;

        if folded.is_some() {
            let ty = if self.ty.wide(lt).is_some() {
                lt
            } else {
                rt
            };

            self.record_expression_type(f, node.a.span, ty, true);
            self.record_expression_type(f, node.b.span, ty, true);
        }

        Ok(folded)
    }

    /// A constant pointer moves by whole elements, and `2 + p` is `p + 2`. `None` leaves the rest
    /// to the type check: the distance between two pointers is a value of the running program,
    /// and an integer minus a pointer is an error.
    fn fold_pointer_arithmetic(
        &mut self,
        op: BinOp,
        lhs: (TypeId, &Value),
        rhs: (TypeId, &Value),
        span: Span,
    ) -> Result<Option<Operand>> {
        if self.ty.types.is_pointer(lhs.0) {
            self.fold_pointer_offset(op, lhs, rhs, span)
        } else if op == BinOp::Add && self.ty.types.is_integer(lhs.0) {
            self.fold_pointer_offset(op, rhs, lhs, span)
        } else {
            Ok(None)
        }
    }

    /// Moves a constant pointer by a constant count of whole elements; `None` when the right side
    /// is not such a count.
    fn fold_pointer_offset(
        &mut self,
        op: BinOp,
        (lt, lv): (TypeId, &Value),
        (rt, rv): (TypeId, &Value),
        span: Span,
    ) -> Result<Option<Operand>> {
        let (Value::Int(address), Value::Int(count)) = (lv, rv) else {
            return Ok(None);
        };

        if self.ty.types.is_pointer(rt) {
            return Ok(None);
        }

        let pointee = self.ty.types.pointee(lt).unwrap();
        let size = if pointee == TypeId::VOID {
            1
        } else {
            self.size_of(pointee, span)?
        };
        let offset = count.wrapping_mul(size as i128);
        let moved = if op == BinOp::Add {
            address.wrapping_add(offset)
        } else {
            address.wrapping_sub(offset)
        };

        Ok(Some(Operand::Const {
            ty: lt,
            value: Value::Int(moved & i128::from(u64::MAX)),
            untyped: false,
            origin: Origin::Computed,
        }))
    }
}

/// The result of the comparison `op` on operands that order as `o`; `None` for another operator.
fn comparison(op: BinOp, o: std::cmp::Ordering) -> Option<Value> {
    use std::cmp::Ordering::{Equal, Greater, Less};
    Some(Value::Bool(match op {
        BinOp::Eq => o == Equal,
        BinOp::Ne => o != Equal,
        BinOp::Lt => o == Less,
        BinOp::Le => o != Greater,
        BinOp::Gt => o == Greater,
        BinOp::Ge => o != Less,
        _ => return None,
    }))
}

/// A numeric constant rounded to `float32`; an integer rounds once, not by way of `float64`.
fn single_num(value: &Value) -> f64 {
    match value {
        Value::Int(i) => f64::from(*i as f32),
        other => f64::from(num(other) as f32),
    }
}

/// The error for a constant division whose divisor is zero, pointing at the divisor.
pub(in crate::sema) fn division_by_zero(divisor: Span) -> Diagnostic {
    Diagnostic::new(
        Code::BinaryDivisionZeroConstant,
        divisor,
        "division by zero in a constant expression",
    )
    .with_help("use a divisor other than zero, or test the divisor before dividing")
}

impl Compiler {
    /// The type a folded operation on two constants has, before what a float side makes of it.
    fn folded_type(&mut self, lhs: &Operand, rhs: &Operand, is_shift: bool) -> TypeId {
        let (lt, rt) = (lhs.ty(), rhs.ty());
        let untyped = |o: &Operand| {
            matches!(
                o,
                Operand::Const {
                    untyped: true,
                    ..
                }
            )
        };

        if is_shift {
            return lt;
        }

        if let Some(joined) = self.ty.join_untyped(lhs, rhs) {
            return joined;
        }

        let plain_int = |t: TypeId| {
            self.ty.types.int_info(t).is_some()
                && !matches!(self.ty.types.kind(t), TypeKind::Enum(_))
        };

        match (untyped(lhs), untyped(rhs)) {
            (true, false) => rt,
            // Two typed integer constants meet in the wider type, as variables do
            // (`cast(s16) 1 + cast(s32) 2` is `s32`).
            (false, false) if lt != rt && plain_int(lt) && plain_int(rt) => {
                if self.implicit_cost(rt, false, lt).is_some() {
                    lt
                } else if self.implicit_cost(lt, false, rt).is_some() {
                    rt
                } else if self.ty.types.int_info(lt).unwrap().0
                    >= self.ty.types.int_info(rt).unwrap().0
                {
                    lt
                } else {
                    rt
                }
            }
            _ => lt,
        }
    }

    /// Folds arithmetic or a comparison on two numbers of which one is a float.
    fn fold_float(
        &self,
        node: Binary<'_>,
        (lt, lv, lu): (TypeId, &Value, bool),
        (rt, rv, ru): (TypeId, &Value, bool),
        ty: TypeId,
        untyped: bool,
        span: Span,
    ) -> Result<Option<Value>> {
        let op = node.op;
        let precision = [lv, rv]
            .into_iter()
            .filter_map(|value| match value {
                Value::Float(v) => Some(v.precision()),
                _ => None,
            })
            .max()
            .unwrap_or_default();

        if self.ty.types.repr(ty) == TypeId::F32
            && !untyped
            && precision == crate::lexer::FloatLiteralPrecision::Float64
        {
            return err(
                Code::BinaryFloatingLiteral,
                span,
                "this floating literal requires float64 precision (use an explicit cast to round it)",
            );
        }

        // Variables of type `float32` round every operand and result to it, and so does
        // the folded constant.
        let is_f32 = |t: TypeId| self.ty.types.repr(t) == TypeId::F32;
        let typed_float = [(lt, lu), (rt, ru)]
            .into_iter()
            .find(|&(t, untyped)| !untyped && self.ty.types.is_float(t));
        // A typed integer keeps all its digits beside an untyped float (`BIG == 16777216.0`).
        let typed_integer = [(lt, lu), (rt, ru)]
            .into_iter()
            .any(|(t, untyped)| !untyped && self.ty.types.is_integer(t));
        let single = !untyped
            && if self.ty.types.is_float(ty) {
                is_f32(ty)
            } else {
                typed_float.map_or(
                    precision != crate::lexer::FloatLiteralPrecision::Float64 && !typed_integer,
                    |(t, _)| is_f32(t),
                )
            };
        // An untyped operand is read by whatever uses the result, so it keeps every format's
        // reading. A typed one is its `float64` value.
        let operand = |value: &Value, ty: TypeId, is_untyped: bool| {
            if single || (!is_untyped && is_f32(ty)) {
                return FloatConst::from_f64(single_num(value));
            }

            match value {
                Value::Float(c) if is_untyped => c.clone(),
                Value::Int(i) if is_untyped => FloatConst::from_int(*i),
                other => FloatConst::from_f64(num(other)),
            }
        };
        let a = operand(lv, lt, lu);
        let b = operand(rv, rt, ru);
        let float = |arith: Arith| {
            let result = FloatConst::binary(arith, &a, &b);
            let result = if single {
                FloatConst::from_f64(f64::from(result.value() as f32))
            } else if !untyped {
                result.typed()
            } else {
                result
            };
            let big = !single && crate::lexer::has_big_float32_exponent(result.value());

            Value::Float(result.with_precision(if big {
                crate::lexer::FloatLiteralPrecision::Float64
            } else {
                precision
            }))
        };

        Ok(match op {
            BinOp::Add => Some(float(Arith::Add)),
            BinOp::Sub => Some(float(Arith::Sub)),
            BinOp::Mul => Some(float(Arith::Mul)),
            BinOp::Div => {
                if b.is_zero() {
                    return Err(Box::new(division_by_zero(node.b.span)));
                }

                Some(float(Arith::Div))
            }
            _ => a
                .value()
                .partial_cmp(&b.value())
                .and_then(|o| comparison(op, o)),
        })
    }

    pub(in crate::sema) fn fold_binary(
        &mut self,
        f: &FnCtx,
        node: Binary<'_>,
        (lhs, rhs): (&Operand, &Operand),
        span: Span,
    ) -> Result<Option<Operand>> {
        let op = node.op;
        let (
            Operand::Const {
                ty: lt,
                value: lv,
                untyped: lu,
                origin: lo,
            },
            Operand::Const {
                ty: rt,
                value: rv,
                untyped: ru,
                origin: ro,
            },
        ) = (lhs, rhs)
        else {
            return Ok(None);
        };

        if !*lu && !*ru {
            if let Some(widened) = self.float16_beside((*lt, lv), *rt) {
                return self.fold_binary(f, node, (&widened, rhs), span);
            }

            if let Some(widened) = self.float16_beside((*rt, rv), *lt) {
                return self.fold_binary(f, node, (lhs, &widened), span);
            }
        }

        if self.ty.wide(*lt).is_some() || self.ty.wide(*rt).is_some() {
            let lhs = self.ty.seen_by(lhs.clone(), *rt).const_value();
            let rhs = self.ty.seen_by(rhs.clone(), *lt).const_value();
            let (Some(lv), Some(rv)) = (lhs, rhs) else {
                return Ok(None);
            };

            for (ty, untyped, value, origin, at) in [
                (*rt, *lu, &lv, *lo, node.a.span),
                (*lt, *ru, &rv, *ro, node.b.span),
            ] {
                if untyped && self.ty.types.repr(ty) == TypeId::F16 {
                    Self::check_float16_constant(value, origin, at)?;
                }
            }

            return self.fold_wide(f, node, (*lt, &lv), (*rt, &rv));
        }

        if matches!(op, BinOp::Add | BinOp::Sub)
            && (self.ty.types.is_pointer(*lt) || self.ty.types.is_pointer(*rt))
        {
            return self.fold_pointer_arithmetic(op, (*lt, lv), (*rt, rv), span);
        }

        let is_shift = matches!(
            op,
            BinOp::Shl | BinOp::Shr | BinOp::ShrLogical | BinOp::Rotl | BinOp::Rotr
        );
        // A shift has the type of its left operand: the count's type does not make the result typed.
        let untyped = *lu && (*ru || is_shift);
        let ty = self.folded_type(lhs, rhs, is_shift);
        // A `float32` constant meeting a literal with more digits than `float32` keeps is
        // folded in `float64`, as the same operation on a variable is.
        let typed_pair = !*lu && !*ru;
        let ty = if !untyped
            && !is_shift
            && self.ty.types.repr(ty) == TypeId::F32
            && ((*lu && lv.requires_float64())
                || (*ru && rv.requires_float64())
                || (typed_pair && self.ty.types.repr(*rt) == TypeId::F64))
        {
            TypeId::F64
        } else {
            ty
        };
        let cmp = |o| comparison(op, o);
        let (left, right, written) = high_bit::operands(
            &self.ty.written,
            self.ty.takes_unsigned(ty),
            (*lt, lv, *lo),
            (*rt, rv, *ro),
        );
        let mut origin = Origin::Computed;
        let result = match (&left, &right) {
            (Value::Int(a), Value::Int(b)) if !self.ty.types.is_float(ty) => {
                let in_type = |v: i128, operand: &Operand| match self.ty.types.int_info(ty) {
                    Some((bits, signed)) if !untyped && !is_shift && operand.is_complement() => {
                        complement_in(v, bits, signed).unwrap_or(v)
                    }
                    _ => v,
                };
                let (a, b) = (in_type(*a, lhs), in_type(*b, rhs));
                let int_op = match op {
                    BinOp::Add => Some(IntOp::Add),
                    BinOp::Sub => Some(IntOp::Sub),
                    BinOp::Mul => Some(IntOp::Mul),
                    BinOp::Div => Some(IntOp::Div),
                    BinOp::Rem => Some(IntOp::Rem),
                    BinOp::BitAnd => Some(IntOp::And),
                    BinOp::BitOr => Some(IntOp::Or),
                    BinOp::BitXor => Some(IntOp::Xor),
                    BinOp::Shl => Some(IntOp::Shl),
                    BinOp::Shr | BinOp::ShrLogical => Some(IntOp::Shr),
                    _ => None,
                };

                if matches!(op, BinOp::Shl | BinOp::Shr | BinOp::ShrLogical) && b < 0 {
                    return err(
                        Code::BinaryNegativeShiftAmount,
                        span,
                        format!("negative shift amount {b} in constant expression"),
                    );
                }

                // An untyped constant is as wide as a constant can be. A typed one may carry a
                // non-integer type (an enum value, a `bool`); those wrap like a 64-bit signed
                // integer.
                let (bits, signed) = if written.is_some() && untyped {
                    (64, true)
                } else if untyped {
                    (128, true)
                } else {
                    self.ty.types.int_info(ty).unwrap_or((64, true))
                };

                // A logical shift reads the value's bits as unsigned, and its result has the
                // type's sign again. An untyped constant is shifted as a 64-bit one.
                let logical = op == BinOp::ShrLogical;
                let shift = |int_op, (a, b): (i128, i128), (bits, signed): (u8, bool)| {
                    if !logical {
                        return int_binop(int_op, a, b, bits, signed);
                    }

                    let width = if untyped {
                        64
                    } else {
                        bits
                    };
                    let pattern = int_binop(IntOp::Or, a, 0, width, false)?;
                    let shifted = int_binop(int_op, pattern, b, width, false)?;

                    int_binop(IntOp::Or, shifted, 0, width, signed)
                };

                match int_op {
                    Some(int_op) => match shift(int_op, (a, b), (bits, signed)) {
                        Ok(x) if untyped && let Some(written) = written => {
                            // `1 / (C + 1)` divides by zero in `s64`, and was reported above;
                            // here the number written is the divisor.
                            let Ok(unsigned) = shift(int_op, written, (128, true)) else {
                                return Err(Box::new(division_by_zero(node.b.span)));
                            };
                            let (value, result) = high_bit::untyped_result(x, unsigned);

                            if let Some(n) = result {
                                origin = Origin::Unsigned(self.ty.written.add(n));
                            }

                            Some(Value::Int(value))
                        }
                        Ok(x) => Some(Value::Int(x)),
                        Err(DivideByZero) => {
                            return Err(Box::new(division_by_zero(node.b.span)));
                        }
                    },
                    None if matches!(op, BinOp::Rotl | BinOp::Rotr) => None,
                    None => cmp(a.cmp(&b)),
                }
            }
            (Value::Int(_) | Value::Float(..), Value::Int(_) | Value::Float(..)) => self
                .fold_float(
                    node,
                    (*lt, &left, *lu),
                    (*rt, &right, *ru),
                    ty,
                    untyped,
                    span,
                )?,
            (Value::Bool(a), Value::Bool(b)) => match op {
                BinOp::Eq => Some(Value::Bool(a == b)),
                BinOp::Ne => Some(Value::Bool(a != b)),
                BinOp::BitAnd => Some(Value::Bool(*a && *b)),
                BinOp::BitOr => Some(Value::Bool(*a || *b)),
                BinOp::BitXor => Some(Value::Bool(*a ^ *b)),
                _ => None,
            },
            (Value::String(a), Value::String(b)) => match op {
                BinOp::Eq => Some(Value::Bool(a == b)),
                BinOp::Ne => Some(Value::Bool(a != b)),
                _ => None,
            },
            (Value::Null, Value::Null) => cmp(std::cmp::Ordering::Equal),
            (Value::Proc(a), Value::Proc(b)) => match op {
                BinOp::Eq => Some(Value::Bool(a == b)),
                BinOp::Ne => Some(Value::Bool(a != b)),
                _ => None,
            },
            _ => None,
        };
        let Some(value) = result else {
            return Ok(None);
        };
        // An integer meeting a float constant is a float: the type of a typed float side, else
        // `float32`, as a variable declared from an untyped float constant is (a constant that
        // `float32` cannot hold stays `float64`).
        let is_cmp = matches!(
            op,
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
        );
        let float_type = [(*lt, *lu), (*rt, *ru)]
            .into_iter()
            .find(|&(t, untyped)| !untyped && self.ty.types.is_float(t))
            .map_or(
                match &value {
                    // Two untyped constants stay untyped, with the type their float side has.
                    _ if untyped && self.ty.types.is_float(*rt) => *rt,
                    // A comparison keeps the constant's own precision.
                    _ if is_cmp => TypeId::F64,
                    Value::Float(v)
                        if v.precision() == crate::lexer::FloatLiteralPrecision::Float64 =>
                    {
                        TypeId::F64
                    }
                    _ => TypeId::F32,
                },
                |(t, _)| t,
            );
        let is_bool = matches!(value, Value::Bool(_));
        let rty = if is_bool
            && !matches!((lv, rv), (Value::Bool(_), Value::Bool(_)) if !matches!(op, BinOp::Eq | BinOp::Ne))
        {
            TypeId::BOOL
        } else if matches!(value, Value::Float(_)) && !self.ty.types.is_float(ty) {
            float_type
        } else if let (true, Value::Int(result)) = (untyped, &value) {
            self.ty.wide_enough(ty, *result)
        } else {
            ty
        };
        let operand_ty = if !self.ty.types.is_float(ty)
            && (matches!(lv, Value::Float(_)) || matches!(rv, Value::Float(_)))
        {
            float_type
        } else {
            ty
        };

        self.record_expression_type(f, node.a.span, operand_ty, true);
        self.record_expression_type(
            f,
            node.b.span,
            if is_shift {
                *rt
            } else {
                operand_ty
            },
            true,
        );
        Ok(Some(Operand::Const {
            ty: rty,
            value,
            untyped: untyped && !is_bool,
            origin: if untyped && (lhs.has_own_type() || (!is_shift && rhs.has_own_type())) {
                Origin::Run
            } else {
                origin
            },
        }))
    }
}
