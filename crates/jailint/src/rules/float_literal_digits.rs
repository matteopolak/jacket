//! `float_literal_digits`: a float literal that `float32` cannot hold to the digits written.
//!
//! `f: float32 = 724.301127;` rounds to `724.30115`, and `x := 123456789.0;` is a `float32` in
//! jaic. Other Jai compilers reject the first as having more digits than `float32` holds, and
//! make the second a `float64`, so the same code computes with different precision. Write the
//! literal with the digits `float32` keeps, or give the variable the type it should have.
//!
//! Fires on a decimal float literal that ends up a `float32` when the shortest decimal that reads
//! back as the nearest `float32` is not the literal's own value: the value of a declaration typed
//! `float32` or `float`, of an untyped `x := 1.5;`, an assignment to a `float32`, or an operand
//! beside a `float32`. `0h` literals are exact and skipped. Off by default (`compatibility`).
use jaic::ast::walk::Node;
use jaic::ast::{AssignOp, BinOp, Expr, ExprKind as E, StmtKind as S, UnOp};
use jaic::types::TypeId;

use crate::Finding;
use crate::syntax::Cx;

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo = super::RuleInfo {
    name: "float_literal_digits",
    category: crate::config::Category::Compatibility,
    summary: "a float literal with more digits than `float32` holds, used as a `float32`",
    check,
    scope: super::Scope::Procedure,
};

pub(crate) fn check(cx: &Cx, out: &mut Vec<Finding>) {
    super::walk_typed(cx, &mut |n, chain| {
        let Some(e) = n.expr() else {
            return;
        };
        let E::Float(value, ..) = &e.kind else {
            return;
        };

        if cx.ty(e) != Some(TypeId::F32) || cx.src(e.span).starts_with("0h") || !value.is_finite() {
            return;
        }

        if !ends_up_float32(cx, e, chain) {
            return;
        }

        if !holds_digits(*value) {
            out.push(super::finding(
                e.span,
                format!(
                    "`{}` has more digits than `float32` holds: other Jai compilers reject it as a `float32` and make an untyped variable a `float64`",
                    cx.src(e.span)
                ),
                Some("write the digits `float32` keeps, or declare the type: `x: float64 = ...`".into()),
            ));
        }
    });
}

/// The nearest `float32` prints (shortest, round-trip) as `value`.
fn holds_digits(value: f64) -> bool {
    let near = value as f32;

    format!("{near}")
        .parse::<f64>()
        .is_ok_and(|shown| shown.to_bits() == value.to_bits())
}

/// Where the literal goes makes it a `float32` (its own type is `float32` before any
/// conversion to a wider target).
fn ends_up_float32(cx: &Cx, lit: &Expr, chain: &[Node<'_>]) -> bool {
    // The literal with the signs written before it.
    let mut whole = lit;
    let mut up = chain.len();

    while up > 0
        && let Node::Expr(p) = chain[up - 1]
        && matches!(p.kind, E::Unary(UnOp::Neg | UnOp::Plus, _))
    {
        whole = p;
        up -= 1;
    }

    let float32 = |e: &Expr| cx.ty(e) == Some(TypeId::F32);

    match up.checked_sub(1).map(|i| chain[i]) {
        Some(Node::Stmt(s)) => match &s.kind {
            S::Decl(d) if d.value.as_ref().is_some_and(|v| v.span == whole.span) => match &d.ty {
                Some(t) => matches!(cx.src(t.span).trim(), "float32" | "float"),
                None => d.kind == jaic::ast::DeclKind::Var,
            },
            S::Assign {
                op: AssignOp::Assign,
                lhs,
                rhs,
            } => match (lhs.as_slice(), rhs.as_slice()) {
                ([target], [value]) => value.span == whole.span && float32(target),
                _ => false,
            },
            _ => false,
        },
        Some(Node::Expr(p)) => match &p.kind {
            E::Binary(BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div, a, b) => {
                let other = if a.span == whole.span {
                    b
                } else {
                    a
                };

                !cx.constant(other) && float32(other)
            }
            _ => false,
        },
        None => false,
    }
}
