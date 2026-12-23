//! Checking the operands of a binary expression.
use super::{is_comparison, is_complement_literal, is_number_literal, is_shift};
use crate::ast::BinOp;
use crate::diagnostics::Code;
use crate::sema::TypeState;
use crate::sema::calls::binop_text;
use crate::sema::convert::Site;
use crate::sema::expr::{is_bare_cast, takes_sibling_type};
use crate::sema::lower::{FnCtx, Operand};
use crate::sema::{Compiler, Diagnostic, Result, ScopeId, Span, TypeId, Value, ast, err};
use crate::types::TypeKind;

impl Compiler {
    /// Check both operands of `a op b`, each with the type the other or `expected` gives it.
    pub(super) fn binary_operands(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        op: BinOp,
        a: &ast::Expr,
        b: &ast::Expr,
        expected: Option<TypeId>,
    ) -> Result<(Operand, Operand)> {
        let is_cmp = is_comparison(op);
        let is_shift = is_shift(op);

        for operand in [a, b] {
            if matches!(operand.kind, ast::ExprKind::Ifx { .. }) {
                self.pr.ifx_operands.insert(operand.span);
            }
        }

        let lhs_expected = if is_cmp {
            None
        } else if is_shift {
            // `cast(float) (1 << n)` shifts an integer.
            expected.filter(|&t| self.ty.types.is_integer(self.ty.types.repr(t)))
        } else {
            expected
        };
        // `.FIRST == x`, `xx err == GL_FALSE`, `xx a + n`, `.FLAG & x.flags`: an operand with no
        // type of its own takes its sibling's type, so the sibling is checked first. The
        // expected type of the whole expression does not reach the waiting operand when the
        // sibling has a type, and a comparison settles an untyped sibling to its default.
        // Shifts type their operands apart.
        let mut early_rhs = None;
        let mut lhs = if !is_shift && takes_sibling_type(a, b) {
            let r = self.check_expr(f, scope, b, lhs_expected)?;
            let typed = !matches!(
                r,
                Operand::Const {
                    untyped: true,
                    ..
                }
            );
            let hint = if is_cmp || typed {
                Some(r.ty())
            } else if lhs_expected.is_none()
                && is_bare_cast(a)
                && let Operand::Const {
                    ty,
                    value,
                    ..
                } = &r
            {
                // `xx (x + 1) % 20`: with nothing else to go by, the cast goes to the literal's type.
                Some(self.ty.default_untyped(*ty, value))
            } else {
                lhs_expected
            };
            let l = self.check_expr(f, scope, a, hint)?;

            early_rhs = Some(r);
            l
        } else if lhs_expected.is_some() && is_number_literal(a) {
            // `x: float32 = 0 - w`: the literal is matched with `w`, not with the declaration, so
            // the subtraction is in `u16` and only its result converts. It stays untyped here and
            // takes the right operand's type below; with an untyped right operand, both fold
            // under the expected type as before.
            self.check_expr(f, scope, a, None)?
        } else {
            let own = is_complement_literal(a) && !is_shift && !is_cmp;

            self.check_expr(
                f,
                scope,
                a,
                if own {
                    None
                } else {
                    lhs_expected
                },
            )?
        };

        if let Operand::PolyStruct(ps) = lhs {
            lhs = Operand::Type(self.ty.poly_struct_type(ps));
        }

        // Inferred enum members on the right take the left operand's type.
        let pointer_lhs = self.ty.types.is_pointer(self.ty.types.repr(lhs.ty()));
        let pointer_offset = matches!(op, BinOp::Add | BinOp::Sub) && pointer_lhs;
        let pointer_bits =
            matches!(op, BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor) && pointer_lhs;
        let rhs_expected = if is_shift || pointer_bits {
            None
        } else if pointer_offset {
            // `p += ifx c then 3 else 1`: the offset is an integer.
            Some(TypeId::S64)
        } else {
            let typed = !matches!(
                lhs,
                Operand::Const {
                    untyped: true,
                    ..
                }
            );
            // `x: float32 = n - m * 0.5`: an integer on the left does not make the right a
            // computation in integers when the result is a float; `m * 0.5` is a `float32`.
            let float_result = expected
                .filter(|&t| self.ty.types.is_float(self.ty.types.repr(t)))
                .filter(|_| {
                    !is_cmp
                        && self.ty.types.is_integer(self.ty.types.repr(lhs.ty()))
                        && matches!(b.kind, ast::ExprKind::Binary(..))
                        && !is_number_literal(b)
                });

            typed.then(|| float_result.unwrap_or_else(|| lhs.ty()))
        };
        let mut rhs = if let Some(r) = early_rhs {
            r
        } else {
            self.check_expr(
                f,
                scope,
                b,
                if is_complement_literal(b) && !is_shift && !is_cmp {
                    None
                } else {
                    rhs_expected.or(if is_cmp || is_shift {
                        None
                    } else {
                        expected
                    })
                },
            )?
        };

        if let Operand::PolyStruct(ps) = rhs {
            rhs = Operand::Type(self.ty.poly_struct_type(ps));
        }

        // `s[0] == "-"`, `c - "0"`: a one-byte string constant next to a `u8` compares and
        // offsets as that byte. Wider integers do not take the conversion.
        if is_cmp || matches!(op, BinOp::Add | BinOp::Sub) {
            let byte_of = |c: &Compiler, op: &Operand, other: &Operand| match op {
                Operand::Const {
                    value: Value::String(bytes),
                    ..
                } if bytes.len() == 1 && c.ty.types.repr(other.ty()) == TypeId::U8 => {
                    Some(Operand::untyped_int(bytes[0] as i128))
                }
                _ => None,
            };

            if let Some(b) = byte_of(self, &rhs, &lhs) {
                rhs = b;
            } else if let Some(b) = byte_of(self, &lhs, &rhs) {
                lhs = b;
            }
        }

        Ok((lhs, rhs))
    }

    /// Two procedure names compare as their addresses, and a procedure name compared with a
    /// procedure value takes the value's type.
    pub(super) fn procedure_operands(
        &mut self,
        f: &mut FnCtx,
        lhs: Operand,
        rhs: Operand,
        span: Span,
    ) -> Result<(Operand, Operand)> {
        match (&lhs, &rhs) {
            (Operand::Procs(l), Operand::Procs(r)) if l.len() == 1 && r.len() == 1 => {
                let (lt, rt) = (self.proc_type(l[0], span)?, self.proc_type(r[0], span)?);

                Ok((
                    self.value_as(f, lhs, lt, span)?,
                    self.value_as(f, rhs, rt, span)?,
                ))
            }
            (Operand::Procs(_), Operand::Procs(_)) => Ok((lhs, rhs)),
            // `proc == null` asks whether the procedure's own address is null.
            (
                Operand::Procs(p),
                Operand::Const {
                    value: Value::Null,
                    ..
                },
            ) if p.len() == 1 => {
                let ty = self.proc_type(p[0], span)?;
                Ok((self.value_as(f, lhs, ty, span)?, rhs))
            }
            (
                Operand::Const {
                    value: Value::Null,
                    ..
                },
                Operand::Procs(p),
            ) if p.len() == 1 => {
                let ty = self.proc_type(p[0], span)?;
                Ok((lhs, self.value_as(f, rhs, ty, span)?))
            }
            (_, Operand::Procs(_)) => {
                let ty = lhs.ty();
                Ok((lhs, self.value_as(f, rhs, ty, span)?))
            }
            (Operand::Procs(_), _) => {
                let ty = rhs.ty();
                Ok((self.value_as(f, lhs, ty, span)?, rhs))
            }
            _ => Ok((lhs, rhs)),
        }
    }

    /// `op` converted to `ty` and loaded as a value.
    fn value_as(&mut self, f: &mut FnCtx, op: Operand, ty: TypeId, span: Span) -> Result<Operand> {
        let converted = self.convert(f, op, ty, Site::opaque(span))?;
        let (ty, val) = self.rvalue(f, converted, span)?;

        Ok(Operand::Value {
            ty,
            val,
        })
    }
}

impl TypeState {
    /// `x / 0` and `x % 0` with a literal zero cannot run; a float divisor gives an infinity.
    pub(super) fn reject_literal_zero_divisor(
        &self,
        op: BinOp,
        lty: TypeId,
        expected: Option<TypeId>,
        divisor: &ast::Expr,
    ) -> Result<()> {
        let is_float = |t: TypeId| self.types.is_float(self.types.repr(t));

        if matches!(op, BinOp::Div | BinOp::Rem)
            && matches!(&divisor.kind, ast::ExprKind::Int(v, ..) if v.get() == 0)
            && self.types.is_integer(lty)
            && !expected.is_some_and(is_float)
        {
            return err(
                Code::BinaryDivisionZeroConstant,
                divisor.span,
                "division by zero: the divisor is a literal zero",
            );
        }

        Ok(())
    }

    /// Arrays (`[]T`, `[N]T`, `[..]T`) have no `==`; strings do.
    pub(super) fn reject_array_comparison(
        &self,
        op: BinOp,
        lty: TypeId,
        rty: TypeId,
        span: Span,
    ) -> Result<()> {
        for t in [lty, rty] {
            if matches!(self.types.kind(self.types.repr(t)), TypeKind::Array { .. }) {
                let symbol = binop_text(op);

                return Err(Box::new(
                    Diagnostic::new(
                        Code::BinaryArraysCannotCompared,
                        span,
                        format!("arrays cannot be compared with `{symbol}`"),
                    )
                    .with_note(
                        span,
                        format!("the compared type is `{}`", self.types.name(t)),
                    )
                    .with_help("compare the lengths and elements in a loop"),
                ));
            }
        }

        Ok(())
    }
}
