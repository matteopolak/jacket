//! Unifying operand types. What the operation then does is decided in `operation.rs`.
use super::{Binary, Unified, is_comparison, is_shift};
use crate::ast::BinOp;
use crate::diagnostics::Code;
use crate::sema::calls::binop_text;
use crate::sema::lower::{FnCtx, Operand, Origin};
use crate::sema::{Compiler, Diagnostic, Result, Span, TypeId, Value, ast, err};
use crate::types::TypeKind;
use crate::wide_float::WideFloat;

impl Compiler {
    /// Convert both operands to the operation's type and load them. Returns that type, the
    /// right operand's type (a shift amount keeps its own) and the two values.
    pub(super) fn unify_binary_operands(
        &mut self,
        f: &mut FnCtx,
        node: Binary<'_>,
        (mut lhs, mut rhs): (Operand, Operand),
        expected: Option<TypeId>,
        span: Span,
    ) -> Result<Unified> {
        let Binary {
            op,
            a,
            b,
            ..
        } = node;
        let is_shift = is_shift(op);
        // An integer variable meeting an untyped float constant (`n * 0.5`) is converted to float.
        let is_float_lit = |o: &Operand| {
            matches!(
                o,
                Operand::Const {
                    value: Value::Float(_),
                    untyped: true,
                    ..
                }
            )
        };
        let is_int_value = |s: &Self, o: &Operand| {
            !matches!(
                o,
                Operand::Const {
                    untyped: true,
                    ..
                }
            ) && s.ty.types.is_integer(o.ty())
                && !matches!(s.ty.types.kind(o.ty()), TypeKind::Enum(_))
        };

        // The float an integer becomes when it meets an untyped float constant: the type the
        // context expects, when it is a float the constant fits, and otherwise the type a
        // variable declared from the constant has (`float32` unless the constant needs more).
        let float_for = |s: &Self, constant: &Operand| {
            let value = constant.const_value().unwrap();
            let fits = |t: TypeId| match &value {
                Value::Float(x) if s.ty.types.wide_float(t) == Some(WideFloat::Binary16) => {
                    crate::sema::wide::out_of_float16(&Value::Float(x.clone())).is_none()
                }
                Value::Float(x) => {
                    t != TypeId::F32
                        || (x.precision() != crate::lexer::FloatLiteralPrecision::Float64
                            && crate::sema::convert::float32_holds(x.value()))
                }
                _ => true,
            };

            expected
                .map(|t| s.ty.types.repr(t))
                .filter(|&t| {
                    (s.ty.types.is_float(t) || s.ty.types.wide_float(t).is_some()) && fits(t)
                })
                .unwrap_or_else(|| {
                    // A comparison keeps the constant's own precision, so no integer is rounded
                    // to compare with it.
                    if is_comparison(op) {
                        s.ty.default_untyped(constant.ty(), &value)
                    } else {
                        s.ty.declared_untyped(constant.ty(), &value)
                    }
                })
        };

        if !is_shift && is_float_lit(&rhs) && is_int_value(self, &lhs) {
            let ty = float_for(self, &rhs);

            lhs = self.explicit_cast(f, lhs, ty, ast::CastFlags::default(), span)?;
        } else if !is_shift && is_float_lit(&lhs) && is_int_value(self, &rhs) {
            let ty = float_for(self, &lhs);

            rhs = self.explicit_cast(f, rhs, ty, ast::CastFlags::default(), span)?;
        }

        // Comparing integers compares their values: a distinct integer type meets another
        // integer type as the type it is made from.
        if is_comparison(op)
            && lhs.ty() != rhs.ty()
            && !matches!(
                lhs,
                Operand::Const {
                    untyped: true,
                    ..
                }
            )
            && !matches!(
                rhs,
                Operand::Const {
                    untyped: true,
                    ..
                }
            )
        {
            for operand in [&mut lhs, &mut rhs] {
                let ty = operand.ty();
                let base = self.ty.types.repr(ty);

                if base != ty && is_int_value(self, operand) {
                    *operand = self.explicit_cast(
                        f,
                        operand.clone(),
                        base,
                        ast::CastFlags::default(),
                        span,
                    )?;
                }
            }
        }

        // Unify operand types.
        let ty = self.binary_operand_type(&lhs, &rhs, expected, op, (a, b), span)?;

        // A negative constant cannot meet a `u64`: nothing wider takes its place.
        if !is_shift {
            for (at, constant, other) in [(b.span, &rhs, &lhs), (a.span, &lhs, &rhs)] {
                if let Operand::Const {
                    value: Value::Int(v),
                    untyped: true,
                    ..
                } = constant
                    && *v < 0
                    && !matches!(
                        other,
                        Operand::Const {
                            untyped: true,
                            ..
                        }
                    )
                    && self.ty.types.int_info(other.ty()) == Some((64, false))
                    && !matches!(self.ty.types.kind(other.ty()), TypeKind::Enum(_))
                {
                    let name = self.ty.types.name(other.ty());

                    return Err(Box::new(
                        Diagnostic::new(
                            Code::BinarySignednessMismatchConstant,
                            at,
                            format!("the constant {v} is negative and does not fit in `{name}`"),
                        )
                        .with_help(format!(
                            "`{name}` is unsigned: use a non-negative constant, or cast the other operand to a signed type"
                        )),
                    ));
                }
            }
        }

        if self.ty.types.repr(ty) == TypeId::BOOL
            && matches!(
                op,
                BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem
            )
        {
            let symbol = binop_text(op);

            return err(
                Code::BinaryOperatorNotDefined,
                span,
                format!("operator `{symbol}` is not defined for bool"),
            );
        }

        // A literal that met the other operand's type takes it as a bit pattern
        // (`mask & ~0x7` with a `u32` mask).
        if !is_shift {
            lhs = self.ty.literal_as_bits(lhs, ty);
            rhs = self.ty.literal_as_bits(rhs, ty);
        }

        // A negative untyped shift amount is a bit pattern of the amount's type, which shifts every
        // bit out: `a << (64 - x)` with a baked `x` of 127 sits in code that never runs but still
        // has to compile.
        if is_shift
            && let Operand::Const {
                ty,
                value: value @ Value::Int(v),
                untyped: true,
                ..
            } = &rhs
            && *v < 0
        {
            rhs = Operand::Const {
                ty: *ty,
                value: value.clone(),
                untyped: true,
                origin: Origin::Named,
            };
        }

        let rhs_ty = if is_shift {
            self.ty.shift_amount_type(&rhs, ty)
        } else {
            ty
        };
        // An integer value meeting a float converts like `cast(float) x`.
        let int_to_float = |s: &Self, o: &Operand| {
            let types = &s.ty.types;
            let float = types.is_float(ty) || types.wide_float(ty).is_some();
            // A literal takes the float's type instead, which checks that it fits.
            let integer = (types.is_integer(o.ty()) || types.wide_int(o.ty()).is_some())
                && !matches!(
                    o,
                    Operand::Const {
                        untyped: true,
                        ..
                    }
                );

            !is_shift && float && integer
        };

        if int_to_float(self, &lhs) {
            lhs = self.explicit_cast(f, lhs, ty, ast::CastFlags::default(), span)?;
        }

        if int_to_float(self, &rhs) {
            rhs = self.explicit_cast(f, rhs, ty, ast::CastFlags::default(), span)?;
        }

        if ty == TypeId::VOID_PTR && matches!(self.ty.types.kind(lhs.ty()), TypeKind::Proc(_)) {
            lhs = self.explicit_cast(f, lhs, ty, ast::CastFlags::default(), span)?;
        }

        if ty == TypeId::VOID_PTR && matches!(self.ty.types.kind(rhs.ty()), TypeKind::Proc(_)) {
            rhs = self.explicit_cast(f, rhs, ty, ast::CastFlags::default(), span)?;
        }

        let lhs = self.convert(f, lhs, ty, a)?;
        let rhs = self.convert(f, rhs, rhs_ty, b)?;
        let (_, x) = self.rvalue(f, lhs, span)?;
        let (_, y) = self.rvalue(f, rhs, span)?;

        Ok(Unified {
            ty,
            rhs_ty,
            x,
            y,
        })
    }
}
