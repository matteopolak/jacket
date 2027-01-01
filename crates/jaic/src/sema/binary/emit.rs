//! Unifying operand types and emitting the operation, with its overflow check.
use std::cmp::Ordering;
use std::sync::Arc;

use super::{Binary, Unified, arith_op, cmp_op, is_comparison, is_shift};
use crate::ast::BinOp;
use crate::diagnostics::Code;
use crate::ir::{CmpOp, Ty};
use crate::sema::calls::binop_text;
use crate::sema::lower::{FnCtx, Operand, Origin};
use crate::sema::scope::Resolved;
use crate::sema::{Compiler, Diagnostic, Result, Span, Sym, TypeId, Value, ast, err, ir};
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

    /// Emit `x op y` on values of type `ty` (`rhs_ty` for a shift amount).
    pub(super) fn emit_binary(
        &mut self,
        f: &mut FnCtx,
        op: BinOp,
        values: Unified,
        span: Span,
    ) -> Result<Operand> {
        let Unified {
            ty,
            rhs_ty,
            x,
            y,
        } = values;
        let (is_cmp, is_shift) = (is_comparison(op), is_shift(op));

        if ty == TypeId::STRING && is_cmp {
            return self.string_compare(f, op, x, y, span);
        }

        if let Some(wide) = self.ty.wide(ty)
            && (!is_shift || matches!(wide, crate::sema::wide::Wide::Int(_)))
        {
            return self.wide_binary(f, (ty, rhs_ty), op, (x, y), span);
        }

        let Some(t) = self.ir_ty(ty) else {
            let structure = matches!(
                self.ty.types.kind(self.ty.types.repr(ty)),
                TypeKind::Struct(_)
            );

            if structure && matches!(op, BinOp::Eq | BinOp::Ne) {
                return crate::sema::err_help(
                    Code::BinaryOperatorNotDefined2,
                    span,
                    format!(
                        "operator {} is not defined for {}",
                        crate::sema::calls::binop_text(op),
                        self.ty.types.name(ty)
                    ),
                    "compare its members, or declare `operator ==` for the struct",
                );
            }

            if is_cmp && matches!(op, BinOp::Eq | BinOp::Ne) {
                // Other aggregate values: bytewise.
                let size = self.size_of(ty, span)?;
                let n = f.b.iconst(Ty::I64, size);
                let r =
                    f.b.intrinsic(ir::Intrinsic::Memcmp, vec![x, y, n], &[Ty::I16]);
                let zero = f.b.iconst(Ty::I16, 0);
                let cmp = if op == BinOp::Eq {
                    CmpOp::Eq
                } else {
                    CmpOp::Ne
                };

                return Ok(Operand::Value {
                    ty: TypeId::BOOL,
                    val: f.b.cmp(cmp, Ty::I16, r.get(0), zero),
                });
            }

            return err(
                Code::BinaryOperatorNotDefined2,
                span,
                format!(
                    "operator {} is not defined for {}",
                    crate::sema::calls::binop_text(op),
                    self.ty.types.name(ty)
                ),
            );
        };
        let signed = self.ty.types.int_info(ty).is_some_and(|(_, s)| s);

        if is_cmp {
            let cmp = cmp_op(op, t.is_float(), signed);

            return Ok(Operand::Value {
                ty: TypeId::BOOL,
                val: f.b.cmp(cmp, t, x, y),
            });
        }

        if matches!(op, BinOp::Div | BinOp::Rem) && !t.is_float() && !f.type_only {
            // Native code reports a division by zero through Runtime_Support.
            self.note_check_handler(span)?;
        }

        let ir_op = arith_op(op, t.is_float(), signed).ok_or_else(|| {
            Box::new(Diagnostic::new(
                Code::BinaryOperatorNotDefined2,
                span,
                format!(
                    "operator {} is not defined for {}",
                    crate::sema::calls::binop_text(op),
                    self.ty.types.name(ty)
                ),
            ))
        })?;

        if t == Ty::Ptr {
            return Err(Box::new(
                Diagnostic::new(
                    Code::BinaryArithmeticOperator,
                    span,
                    format!(
                        "operator `{}` is not defined for `{}`",
                        crate::sema::calls::binop_text(op),
                        self.ty.types.name(ty)
                    ),
                )
                .with_help(
                    "a pointer takes `+` and `-` with an integer; to compute on the address, cast it to an integer first",
                ),
            ));
        }

        let y = if is_shift {
            let rt = self.ir_ty(rhs_ty).unwrap();

            let (from, to) = (
                rt.size(&self.options.layout()),
                t.size(&self.options.layout()),
            );

            match from.cmp(&to) {
                Ordering::Equal => y,
                Ordering::Less => f.b.conv(ir::ConvOp::ZExt, rt, t, y),
                // A rotation by a count and by that count in the value's bits are the same.
                Ordering::Greater if matches!(op, BinOp::Rotl | BinOp::Rotr) => {
                    f.b.conv(ir::ConvOp::Trunc, rt, t, y)
                }
                Ordering::Greater => {
                    // A count of the value's width or more gives the same result however large
                    // it is, so one that does not fit becomes all ones rather than losing its
                    // high bits.
                    let width = f.b.iconst(rt, to * 8);
                    let over = f.b.cmp(CmpOp::UGe, rt, y, width);
                    let over = f.b.conv(ir::ConvOp::ZExt, Ty::I8, t, over);
                    let zero = f.b.iconst(t, 0);
                    let mask = f.b.bin(ir::BinOp::Sub, t, zero, over);
                    let low = f.b.conv(ir::ConvOp::Trunc, rt, t, y);

                    f.b.bin(ir::BinOp::Or, t, low, mask)
                }
            }
        } else {
            y
        };
        let val = f.b.bin(ir_op, t, x, y);

        if !f.type_only
            && matches!(ir_op, ir::BinOp::Add | ir::BinOp::Sub)
            && self.ty.types.is_integer(ty)
            && let Some(record) = &mut f.lifetimes
        {
            record.push(
                f.b.current,
                crate::ide::lifetimes::LifetimeEvent::IntegerBinary {
                    value: val,
                    left: x,
                    right: y,
                    op: ir_op,
                    left_constant: None,
                    right_constant: None,
                },
            );
        }

        if self.options.arithmetic_overflow_check() != 0
            && !f.checks_off.no_aoc()
            && !f.type_only
            && matches!(ir_op, ir::BinOp::Add | ir::BinOp::Sub | ir::BinOp::Mul)
            && self.ty.types.is_integer(ty)
            && !matches!(self.ty.types.kind(ty), TypeKind::Enum(_))
        {
            self.emit_overflow_check(f, (ir_op, signed, t), (x, y), span)?;
        }

        Ok(Operand::Value {
            ty,
            val,
        })
    }

    /// After `x op y` on integers of IR type `t`: call the runtime's `__arithmetic_overflow`
    /// when the result did not fit (`Build_Options.arithmetic_overflow_check`).
    pub(in crate::sema) fn emit_overflow_check(
        &mut self,
        f: &mut FnCtx,
        (op, signed, t): (ir::BinOp, bool, Ty),
        (x, y): (ir::Val, ir::Val),
        span: Span,
    ) -> Result<()> {
        use ir::Intrinsic as I;
        let intrinsic = match (op, signed) {
            (ir::BinOp::Add, true) => I::SAddOverflow,
            (ir::BinOp::Add, false) => I::UAddOverflow,
            (ir::BinOp::Sub, true) => I::SSubOverflow,
            (ir::BinOp::Sub, false) => I::USubOverflow,
            (ir::BinOp::Mul, true) => I::SMulOverflow,
            _ => I::UMulOverflow,
        };

        if self.ns.runtime_support.is_none() {
            return Ok(());
        }

        let width = f.b.iconst(Ty::I64, t.size(&self.options.layout()));
        let overflowed =
            f.b.intrinsic(intrinsic, vec![x, y, width], &[Ty::I8])
                .get(0);
        let fail = f.b.new_block();
        let cont = f.b.new_block();

        f.b.check_branch(overflowed, fail, cont, ir::CheckKind::Overflow);
        f.b.switch_to(fail);
        let widen = if signed {
            ir::ConvOp::SExt
        } else {
            ir::ConvOp::ZExt
        };
        let (left, right) = if t == Ty::I64 {
            (x, y)
        } else {
            (
                f.b.conv(widen, t, Ty::I64, x),
                f.b.conv(widen, t, Ty::I64, y),
            )
        };

        self.report_overflow(
            f,
            (op, signed, t.size(&self.options.layout())),
            (left, right),
            span,
        )?;
        f.b.jump(cont);
        f.b.switch_to(cont);
        Ok(())
    }

    /// Call the runtime's `__arithmetic_overflow` for `left op right` (`I64` registers, the
    /// operands or their low 64 bits) on a type of `size` bytes, in a block of its own.
    pub(in crate::sema) fn report_overflow(
        &mut self,
        f: &mut FnCtx,
        (op, signed, size): (ir::BinOp, bool, u64),
        (left, right): (ir::Val, ir::Val),
        span: Span,
    ) -> Result<()> {
        let operator = match op {
            ir::BinOp::Add => 1u64,
            ir::BinOp::Sub => 2,
            _ => 3,
        };
        let Some(runtime) = self.ns.runtime_support else {
            return Ok(());
        };
        let handler = self.module_declarations(runtime, Sym::intern("__arithmetic_overflow"))?;
        let entity = match handler[..] {
            [entity] => entity,
            [] => {
                return err(
                    Code::InternalError,
                    span,
                    "internal compiler error: Runtime_Support does not define `__arithmetic_overflow`",
                );
            }
            _ => {
                return err(
                    Code::InternalError,
                    span,
                    "internal compiler error: Runtime_Support defines `__arithmetic_overflow` more than once",
                );
            }
        };
        let Resolved::Proc(proc) = self.resolve_entity(entity)? else {
            return err(
                Code::InternalError,
                span,
                "internal compiler error: `__arithmetic_overflow` is not a procedure",
            );
        };
        let crate::sema::procs::ProcTarget::Func(func) = self.proc_func(proc, span)? else {
            return err(
                Code::InternalError,
                span,
                "internal compiler error: `__arithmetic_overflow` must be defined in Jai",
            );
        };
        // Layout of the code word: bit 15 fatal, bit 14 signed, bits 7-8 operator, low bits size.
        let code = (u64::from(self.options.arithmetic_overflow_check() == 2) << 15)
            | (u64::from(signed) << 14)
            | (operator << 7)
            | size;
        let code = f.b.iconst(Ty::I16, code);
        let file = self.src.sources.get(span.file);
        let (line, _) = file.line_col(span.start);
        let path: Arc<[u8]> = Arc::from(file.path.to_string().as_bytes());
        let line = f.b.iconst(Ty::I64, line as u64);
        let global = self.out.string_global(&path);
        let filename = f.b.global_addr(global);

        f.b.call(
            ir::Callee::Func(func),
            vec![left, right, code, line, filename],
            &[],
        );
        Ok(())
    }
}
