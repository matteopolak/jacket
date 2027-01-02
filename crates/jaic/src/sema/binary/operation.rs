//! A built-in binary operator on two values of one type, in two halves: [`Compiler::decide`] is
//! all of the checking and answers with an [`Operation`]; emitting that takes only the builder
//! and cannot fail.
use std::cmp::Ordering;
use std::sync::Arc;

use super::{Unified, arith_op, cmp_op, is_comparison, is_shift};
use crate::ast::BinOp;
use crate::diagnostics::Code;
use crate::ir::{Builder, CmpOp, Ty};
use crate::sema::calls::binop_text;
use crate::sema::lower::{FnCtx, Operand};
use crate::sema::nodes::Scalar;
use crate::sema::scope::Resolved;
use crate::sema::{Compiler, Diagnostic, Result, Span, Sym, TypeId, err, ir};
use crate::types::TypeKind;

/// What checking decided a built-in binary operator does.
#[derive(Clone, Copy, Debug)]
pub(in crate::sema) enum Operation {
    Compare {
        cmp: CmpOp,
        at: Ty,
    },
    /// `==` or `!=` of two aggregates of `size` bytes.
    Bytes {
        size: u64,
        equal: bool,
    },
    Scalar {
        op: ir::BinOp,
        at: Ty,
        /// The register type a shift or rotation count comes in.
        count: Option<Count>,
        /// The operands are integers, as the lifetime lints are told of sums and differences.
        integer: bool,
        overflow: Option<Overflow>,
    },
}

#[derive(Clone, Copy, Debug)]
pub(in crate::sema) struct Count {
    from: Ty,
    resize: Resize,
}

#[derive(Clone, Copy, Debug)]
enum Resize {
    None,
    Extend,
    Truncate,
    /// A count too large for the value's register becomes all ones.
    Saturate {
        width: u64,
    },
}

/// An overflow check and what it reports.
#[derive(Clone, Copy, Debug)]
pub(in crate::sema) struct Overflow {
    signed: bool,
    /// The operands' size in bytes.
    size: u64,
    report: Report,
}

/// The call of the runtime's `__arithmetic_overflow`.
#[derive(Clone, Copy, Debug)]
pub(in crate::sema) struct Report {
    func: ir::FuncId,
    code: u16,
    /// The string holding the file's path.
    path: ir::GlobalId,
    line: u64,
}

impl Compiler {
    /// What `x op y` does on values of type `ty` (`rhs_ty` for a shift amount).
    pub(super) fn decide(
        &mut self,
        f: &FnCtx,
        op: BinOp,
        (ty, rhs_ty): (TypeId, TypeId),
        span: Span,
    ) -> Result<Operation> {
        let (is_cmp, is_shift) = (is_comparison(op), is_shift(op));
        let undefined = |compiler: &Self| {
            format!(
                "operator {} is not defined for {}",
                binop_text(op),
                compiler.ty.types.name(ty)
            )
        };

        let Some(at) = self.ir_ty(ty) else {
            let structure = matches!(
                self.ty.types.kind(self.ty.types.repr(ty)),
                TypeKind::Struct(_)
            );

            if structure && matches!(op, BinOp::Eq | BinOp::Ne) {
                return crate::sema::err_help(
                    Code::BinaryOperatorNotDefined2,
                    span,
                    undefined(self),
                    "compare its members, or declare `operator ==` for the struct",
                );
            }

            if is_cmp && matches!(op, BinOp::Eq | BinOp::Ne) {
                return Ok(Operation::Bytes {
                    size: self.size_of(ty, span)?,
                    equal: op == BinOp::Eq,
                });
            }

            return err(Code::BinaryOperatorNotDefined2, span, undefined(self));
        };
        let signed = self.ty.types.int_info(ty).is_some_and(|(_, s)| s);

        if is_cmp {
            return Ok(Operation::Compare {
                cmp: cmp_op(op, at.is_float(), signed),
                at,
            });
        }

        if matches!(op, BinOp::Div | BinOp::Rem) && !at.is_float() && !f.type_only {
            // Native code reports a division by zero through Runtime_Support.
            self.note_check_handler(span)?;
        }

        let ir_op = arith_op(op, at.is_float(), signed).ok_or_else(|| {
            Box::new(Diagnostic::new(
                Code::BinaryOperatorNotDefined2,
                span,
                undefined(self),
            ))
        })?;

        if at == Ty::Ptr {
            return Err(Box::new(
                Diagnostic::new(
                    Code::BinaryArithmeticOperator,
                    span,
                    format!(
                        "operator `{}` is not defined for `{}`",
                        binop_text(op),
                        self.ty.types.name(ty)
                    ),
                )
                .with_help(
                    "a pointer takes `+` and `-` with an integer; to compute on the address, cast it to an integer first",
                ),
            ));
        }

        let count = if is_shift {
            let from = self.ir_ty(rhs_ty).unwrap();
            let layout = self.options.layout();
            let (size, to) = (from.size(&layout), at.size(&layout));
            let resize = match size.cmp(&to) {
                Ordering::Equal => Resize::None,
                Ordering::Less => Resize::Extend,
                // A rotation by a count and by that count in the value's bits are the same.
                Ordering::Greater if matches!(op, BinOp::Rotl | BinOp::Rotr) => Resize::Truncate,
                // A count of the value's width or more gives the same result however large it
                // is, so one that does not fit must not lose its high bits.
                Ordering::Greater => Resize::Saturate {
                    width: to * 8,
                },
            };

            Some(Count {
                from,
                resize,
            })
        } else {
            None
        };
        let checked = self.options.arithmetic_overflow_check() != 0
            && !f.checks_off.no_aoc()
            && !f.type_only
            && matches!(ir_op, ir::BinOp::Add | ir::BinOp::Sub | ir::BinOp::Mul)
            && self.ty.types.is_integer(ty)
            && !matches!(self.ty.types.kind(ty), TypeKind::Enum(_));
        let overflow = if checked {
            let size = at.size(&self.options.layout());

            self.overflow_report((ir_op, signed, size), span)?
                .map(|report| Overflow {
                    signed,
                    size,
                    report,
                })
        } else {
            None
        };

        Ok(Operation::Scalar {
            op: ir_op,
            at,
            count,
            integer: self.ty.types.is_integer(ty),
            overflow,
        })
    }

    /// How an overflow of `op` on a type of `size` bytes is reported; `None` without a runtime.
    pub(in crate::sema) fn overflow_report(
        &mut self,
        (op, signed, size): (ir::BinOp, bool, u64),
        span: Span,
    ) -> Result<Option<Report>> {
        let operator = match op {
            ir::BinOp::Add => 1u64,
            ir::BinOp::Sub => 2,
            _ => 3,
        };
        let Some(runtime) = self.ns.runtime_support else {
            return Ok(None);
        };
        let broken = |what: &str| {
            err(
                Code::InternalError,
                span,
                format!("internal compiler error: {what}"),
            )
        };
        let handler = self.module_declarations(runtime, Sym::intern("__arithmetic_overflow"))?;
        let entity = match handler[..] {
            [entity] => entity,
            [] => return broken("Runtime_Support does not define `__arithmetic_overflow`"),
            _ => return broken("Runtime_Support defines `__arithmetic_overflow` more than once"),
        };
        let Resolved::Proc(proc) = self.resolve_entity(entity)? else {
            return broken("`__arithmetic_overflow` is not a procedure");
        };
        let crate::sema::procs::ProcTarget::Func(func) = self.proc_func(proc, span)? else {
            return broken("`__arithmetic_overflow` must be defined in Jai");
        };
        // Layout of the code word: bit 15 fatal, bit 14 signed, bits 7-8 operator, low bits size.
        let code = (u64::from(self.options.arithmetic_overflow_check() == 2) << 15)
            | (u64::from(signed) << 14)
            | (operator << 7)
            | size;
        let file = self.src.sources.get(span.file);
        let (line, _) = file.line_col(span.start);

        let path: Arc<[u8]> = Arc::from(file.path.to_string().as_bytes());

        Ok(Some(Report {
            func,
            code: code as u16,
            path: self.out.string_global(&path),
            line: line as u64,
        }))
    }

    /// Emit `x op y`: strings and wide numbers as their own kinds, the rest as decided.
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

        if ty == TypeId::STRING && is_comparison(op) {
            return self.string_compare(f, op, x, y, span);
        }

        if let Some(wide) = self.ty.wide(ty)
            && (!is_shift(op) || matches!(wide, crate::sema::wide::Wide::Int(_)))
        {
            return self.wide_binary(f, (ty, rhs_ty), op, (x, y), span);
        }

        let operation = self.decide(f, op, (ty, rhs_ty), span)?;
        let val = self.lower_operation(f, Scalar::Binary(operation), (x, y));

        Ok(Operand::Value {
            ty: if is_comparison(op) {
                TypeId::BOOL
            } else {
                ty
            },
            val,
        })
    }
}

impl Operation {
    /// Emit the operation on `x` and `y`, what the lifetime lints are told of it and the
    /// overflow check that may follow it.
    pub(in crate::sema) fn emit(self, f: &mut FnCtx, (x, y): (ir::Val, ir::Val)) -> ir::Val {
        let val = self.value(&mut f.b, (x, y));

        if let Self::Scalar {
            op: sum @ (ir::BinOp::Add | ir::BinOp::Sub),
            integer: true,
            ..
        } = self
            && !f.type_only
            && let Some(record) = &mut f.lifetimes
        {
            record.push(
                f.b.current,
                crate::ide::lifetimes::LifetimeEvent::IntegerBinary {
                    value: val,
                    left: x,
                    right: y,
                    op: sum,
                    left_constant: None,
                    right_constant: None,
                },
            );
        }

        if let Self::Scalar {
            op,
            at,
            overflow: Some(overflow),
            ..
        } = self
        {
            overflow.emit(&mut f.b, (op, at), (x, y));
        }

        val
    }

    /// Emit the operation alone.
    fn value(self, b: &mut Builder, (x, y): (ir::Val, ir::Val)) -> ir::Val {
        match self {
            Self::Compare {
                cmp,
                at,
            } => b.cmp(cmp, at, x, y),
            Self::Bytes {
                size,
                equal,
            } => {
                let size = b.iconst(Ty::I64, size);
                let order = b.intrinsic(ir::Intrinsic::Memcmp, vec![x, y, size], &[Ty::I16]);
                let zero = b.iconst(Ty::I16, 0);
                let cmp = if equal {
                    CmpOp::Eq
                } else {
                    CmpOp::Ne
                };

                b.cmp(cmp, Ty::I16, order.get(0), zero)
            }
            Self::Scalar {
                op,
                at,
                count,
                ..
            } => {
                let y = count.map_or(y, |count| count.emit(b, at, y));

                b.bin(op, at, x, y)
            }
        }
    }
}

impl Count {
    /// The count `y` in the register type `at` of the value it shifts.
    fn emit(self, b: &mut Builder, at: Ty, y: ir::Val) -> ir::Val {
        let from = self.from;

        match self.resize {
            Resize::None => y,
            Resize::Extend => b.conv(ir::ConvOp::ZExt, from, at, y),
            Resize::Truncate => b.conv(ir::ConvOp::Trunc, from, at, y),
            Resize::Saturate {
                width,
            } => {
                let width = b.iconst(from, width);
                let over = b.cmp(CmpOp::UGe, from, y, width);
                let over = b.conv(ir::ConvOp::ZExt, Ty::I8, at, over);
                let zero = b.iconst(at, 0);
                let mask = b.bin(ir::BinOp::Sub, at, zero, over);
                let low = b.conv(ir::ConvOp::Trunc, from, at, y);

                b.bin(ir::BinOp::Or, at, low, mask)
            }
        }
    }
}

impl Overflow {
    /// After `x op y` on integers of register type `t`: report the overflow when the result did
    /// not fit (`Build_Options.arithmetic_overflow_check`).
    fn emit(self, b: &mut Builder, (op, t): (ir::BinOp, Ty), (x, y): (ir::Val, ir::Val)) {
        use ir::Intrinsic as I;
        let intrinsic = match (op, self.signed) {
            (ir::BinOp::Add, true) => I::SAddOverflow,
            (ir::BinOp::Add, false) => I::UAddOverflow,
            (ir::BinOp::Sub, true) => I::SSubOverflow,
            (ir::BinOp::Sub, false) => I::USubOverflow,
            (ir::BinOp::Mul, true) => I::SMulOverflow,
            _ => I::UMulOverflow,
        };
        let width = b.iconst(Ty::I64, self.size);
        let overflowed = b.intrinsic(intrinsic, vec![x, y, width], &[Ty::I8]).get(0);
        let fail = b.new_block();
        let cont = b.new_block();

        b.check_branch(overflowed, fail, cont, ir::CheckKind::Overflow);
        b.switch_to(fail);
        let widen = if self.signed {
            ir::ConvOp::SExt
        } else {
            ir::ConvOp::ZExt
        };
        let (left, right) = if t == Ty::I64 {
            (x, y)
        } else {
            (b.conv(widen, t, Ty::I64, x), b.conv(widen, t, Ty::I64, y))
        };

        self.report.emit(b, (left, right));
        b.jump(cont);
        b.switch_to(cont);
    }
}

impl Report {
    /// Call the runtime's report for `left op right` (`I64` registers, the operands or their low
    /// 64 bits), in a block of its own.
    pub(in crate::sema) fn emit(self, b: &mut Builder, (left, right): (ir::Val, ir::Val)) {
        let code = b.iconst(Ty::I16, u64::from(self.code));
        let line = b.iconst(Ty::I64, self.line);
        let filename = b.global_addr(self.path);

        b.call(
            ir::Callee::Func(self.func),
            vec![left, right, code, line, filename],
            &[],
        );
    }
}
