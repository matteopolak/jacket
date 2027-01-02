//! Binary operators: operand checking and typing, constant folding, pointer arithmetic and
//! the lowered operation.
mod emit;
mod fold;
pub(in crate::sema) use fold::division_by_zero;
pub(in crate::sema) mod high_bit;
mod logical;
mod operands;
pub(in crate::sema) mod operation;
mod pointers;
mod typing;

use super::calls::Overloaded;
use super::lower::{FnCtx, Operand};
use super::{Compiler, Result, ScopeId, Span, TypeId, Value, ast, ir};
use crate::ast::{BinOp, ExprKind as E};
use crate::diagnostics::Code;
use crate::ir::CmpOp;

/// The operator and operand expressions of a binary expression.
#[derive(Clone, Copy)]
pub(super) struct Binary<'a> {
    /// The expression's identity in the typed tree.
    pub(super) id: ast::AstId,
    pub(super) op: BinOp,
    pub(super) a: &'a ast::Expr,
    pub(super) b: &'a ast::Expr,
}

/// Both operands converted to the operation's type and loaded.
#[derive(Clone, Copy)]
pub(super) struct Unified {
    /// The operation's type.
    ty: TypeId,
    /// The right operand's type (a shift amount keeps its own).
    rhs_ty: TypeId,
    x: ir::Val,
    y: ir::Val,
}

impl Compiler {
    /// `a op b` for every operator but `&&` and `||`: check the operands, then fold, overload,
    /// do pointer arithmetic, or convert both sides to one type and emit the operation.
    pub(super) fn check_binary(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        node: Binary<'_>,
        expected: Option<TypeId>,
        span: Span,
    ) -> Result<Operand> {
        let Binary {
            id,
            op,
            a,
            b,
        } = node;

        if matches!(op, BinOp::And | BinOp::Or) {
            return self.check_logical(f, scope, node, span);
        }

        // `x == ARROW`, `Flags.A | B`: an operand that is a member of the enum on its other
        // side, written without the dot.
        let (bare_a, bare_b) = if is_comparison(op) || is_bitwise(op) {
            (
                self.bare_member_expr(scope, a, None)?,
                self.bare_member_expr(scope, b, None)?,
            )
        } else {
            (None, None)
        };
        let node = Binary {
            id,
            op,
            a: bare_a.as_ref().unwrap_or(a),
            b: bare_b.as_ref().unwrap_or(b),
        };
        let Binary {
            a,
            b,
            ..
        } = node;

        // `cast(float32) ((ifx c then a else b) & mask)`: a float target cannot be the type of an
        // operand of an operator that floats lack, so it does not reach the operands (an `ifx`
        // would widen to it, and the operator would then fail on a float).
        // `(xx flags & MASK) && ok`: `&&` asks its operands for a `bool` to test, which says
        // nothing about the integers an operator inside the operand combines.
        let expected = expected.filter(|&t| t != TypeId::BOOL || is_comparison(op));
        let expected = if is_bitwise(op) || op == BinOp::Rem {
            expected.filter(|&t| !self.ty.types.is_float(self.ty.types.repr(t)))
        } else {
            expected
        };
        let (lhs, rhs) = match self.overload_typed_operands(f, scope, node, span)? {
            Some(operands) => operands,
            None => self.binary_operands(f, scope, op, a, b, expected)?,
        };

        // Type comparisons fold at compile time.
        if let (Operand::Type(x), Operand::Type(y)) = (&lhs, &rhs) {
            return match op {
                BinOp::Eq => Ok(Operand::bool(x == y)),
                BinOp::Ne => Ok(Operand::bool(x != y)),
                _ => crate::sema::err_help(
                    Code::TypesOnlyCompared,
                    span,
                    "types can only be compared with `==` and `!=`",
                    "to order two types by size, compare their sizes: `size_of(A) < size_of(B)`",
                ),
            };
        }

        let (lhs, rhs) = match self.as_scalar_operands(f, scope, op, &lhs, &rhs, span)? {
            Some(operands) => operands,
            None => (lhs, rhs),
        };

        let rejections =
            match self.try_binary_operator_overload(f, scope, node, &lhs, &rhs, span)? {
                Overloaded::Called(result) => return Ok(result),
                Overloaded::Declined(rejections) => rejections,
            };

        // An overload whose `#modify` turned the operands down says why in whatever error the
        // built-in operation gives.
        self.check_builtin_binary(f, scope, node, (lhs, rhs), expected, span)
            .map_err(|error| {
                Box::new(
                    rejections
                        .into_iter()
                        .fold(*error, |d, reason| d.with_note(Span::NONE, reason)),
                )
            })
    }

    /// `a op b` with no overload taking the operands: fold, do pointer arithmetic, or convert
    /// both sides to one type and emit the operation.
    fn check_builtin_binary(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        node: Binary<'_>,
        (lhs, rhs): (Operand, Operand),
        expected: Option<TypeId>,
        span: Span,
    ) -> Result<Operand> {
        let Binary {
            id,
            op,
            b,
            ..
        } = node;

        self.reject_missing_operator(scope, node, &lhs, &rhs, span)?;

        if let (
            Operand::Const {
                ..
            },
            Operand::Const {
                ..
            },
        ) = (&lhs, &rhs)
            && let Some(folded) = self.fold_binary(f, node, (&lhs, &rhs), span)?
        {
            return Ok(folded);
        }

        // Two constants were folded above, and folding reports their zero divisor.
        self.ty
            .reject_literal_zero_divisor(op, lhs.ty(), expected, b)?;
        let (lhs, rhs) = self.procedure_operands(f, lhs, rhs, span)?;
        let (lty, rty) = (lhs.ty(), rhs.ty());

        if matches!(op, BinOp::Eq | BinOp::Ne) {
            self.ty.reject_array_comparison(op, lty, rty, span)?;
        }

        if self.ty.types.is_pointer(lty) && matches!(op, BinOp::Add | BinOp::Sub) {
            return self.pointer_offset(f, op, lhs, rhs, span);
        }

        if self.ty.types.is_pointer(rty) && op == BinOp::Add && self.ty.types.is_integer(lty) {
            // Both operands are evaluated already, in the order written.
            return self.pointer_offset(f, op, rhs, lhs, span);
        }

        if op == BinOp::Sub && self.ty.types.is_pointer(rty) && self.ty.types.is_integer(lty) {
            return crate::sema::err_help(
                Code::BinaryIntegerMinusPointer,
                span,
                "a pointer cannot be subtracted from an integer",
                "write `pointer - count` to move a pointer back, or subtract two pointers to count the elements between them",
            );
        }

        let pointer_and_int = (self.ty.types.is_pointer(lty) && self.ty.types.is_integer(rty))
            || (self.ty.types.is_pointer(rty) && self.ty.types.is_integer(lty));

        if is_bitwise(op) && pointer_and_int {
            return self.mask_pointer(f, op, lhs, rhs, span);
        }

        let values = self.unify_binary_operands(f, node, (lhs, rhs), expected, span)?;

        self.emit_binary(f, scope, (op, id), values, span)
    }
}

fn num(v: &Value) -> f64 {
    match v {
        Value::Int(i) => *i as f64,
        Value::Float(f) => f.value(),
        _ => 0.0,
    }
}

fn cmp_op(op: BinOp, float: bool, signed: bool) -> CmpOp {
    match (op, float, signed) {
        (BinOp::Eq, true, _) => CmpOp::FEq,
        (BinOp::Ne, true, _) => CmpOp::FNe,
        (BinOp::Lt, true, _) => CmpOp::FLt,
        (BinOp::Le, true, _) => CmpOp::FLe,
        (BinOp::Gt, true, _) => CmpOp::FGt,
        (BinOp::Ge, true, _) => CmpOp::FGe,
        (BinOp::Eq, ..) => CmpOp::Eq,
        (BinOp::Ne, ..) => CmpOp::Ne,
        (BinOp::Lt, _, true) => CmpOp::SLt,
        (BinOp::Le, _, true) => CmpOp::SLe,
        (BinOp::Gt, _, true) => CmpOp::SGt,
        (BinOp::Ge, _, true) => CmpOp::SGe,
        (BinOp::Lt, _, false) => CmpOp::ULt,
        (BinOp::Le, _, false) => CmpOp::ULe,
        (BinOp::Gt, _, false) => CmpOp::UGt,
        _ => CmpOp::UGe,
    }
}

fn arith_op(op: BinOp, float: bool, signed: bool) -> Option<ir::BinOp> {
    use ir::BinOp as I;
    Some(match (op, float) {
        (BinOp::Add, true) => I::FAdd,
        (BinOp::Sub, true) => I::FSub,
        (BinOp::Mul, true) => I::FMul,
        (BinOp::Div, true) => I::FDiv,
        (_, true) => return None,
        (BinOp::Add, _) => I::Add,
        (BinOp::Sub, _) => I::Sub,
        (BinOp::Mul, _) => I::Mul,
        (BinOp::Div, _) => {
            if signed {
                I::SDiv
            } else {
                I::UDiv
            }
        }
        (BinOp::Rem, _) => {
            if signed {
                I::SRem
            } else {
                I::URem
            }
        }
        (BinOp::BitAnd, _) => I::And,
        (BinOp::BitOr, _) => I::Or,
        (BinOp::BitXor, _) => I::Xor,
        (BinOp::Shl, _) => I::Shl,
        (BinOp::Shr, _) => {
            if signed {
                I::AShr
            } else {
                I::LShr
            }
        }
        (BinOp::ShrLogical, _) => I::LShr,
        (BinOp::Rotl, _) => I::Rotl,
        (BinOp::Rotr, _) => I::Rotr,
        _ => return None,
    })
}

/// `~7`, `~0`: the complement of a constant. It is a 64-bit pattern whatever the other operand
/// is, so it does not adapt to the width of that operand.
fn is_complement_literal(e: &ast::Expr) -> bool {
    matches!(&e.kind, E::Unary(ast::UnOp::BitNot, x) if is_number_literal(x))
}

/// A numeric literal, possibly signed or parenthesised arithmetic of literals (`-1`, `(2 * 3)`):
/// an expression that is an untyped constant whatever the context.
pub(in crate::sema) fn is_number_literal(e: &ast::Expr) -> bool {
    match &e.kind {
        E::Int(..) | E::Float(..) => true,
        E::Unary(ast::UnOp::Neg | ast::UnOp::Plus | ast::UnOp::BitNot, x) => is_number_literal(x),
        E::Binary(_, a, b) => is_number_literal(a) && is_number_literal(b),
        _ => false,
    }
}

/// Arithmetic of integer literals and names (`SCALE * 2`, `-LIMIT`): no float literal and no
/// call, so nothing in it asks for a float type.
pub(in crate::sema) fn is_integer_arithmetic(e: &ast::Expr) -> bool {
    match &e.kind {
        E::Int(..) | E::Ident(..) => true,
        E::Unary(ast::UnOp::Neg | ast::UnOp::Plus | ast::UnOp::BitNot, x) => {
            is_integer_arithmetic(x)
        }
        E::Binary(_, a, b) => is_integer_arithmetic(a) && is_integer_arithmetic(b),
        _ => false,
    }
}

fn is_comparison(op: BinOp) -> bool {
    matches!(
        op,
        BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
    )
}

fn is_shift(op: BinOp) -> bool {
    matches!(
        op,
        BinOp::Shl | BinOp::Shr | BinOp::ShrLogical | BinOp::Rotl | BinOp::Rotr
    )
}

fn is_bitwise(op: BinOp) -> bool {
    matches!(op, BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor)
}
