//! `constant_fold`: a constant expression that other Jai compilers fold differently or reject.
//!
//! - `cast(float64) cast(float32) 724.301127` keeps the `float32` rounding at run time; other
//!   Jai compilers drop it when folding a constant.
//! - `K == -1` with `K :: cast(s8) 0xff` compares by value in jaic, and is false elsewhere for
//!   a narrow signed constant (`s8`, `s16`, `s32`).
//! - `-((cast(s32) -14) >> 29)` negates a folded shift or rotation of a signed constant, which
//!   other Jai compilers reject.
//!
//! To build the same everywhere, compute the value in a variable, or write the constant's final
//! value.
//!
//! Fires on those three forms by the checked types. Off by default (`compatibility`).
use jaic::ast::{BinOp, Expr, ExprKind as E, UnOp};
use jaic::types::TypeId;

use crate::Finding;
use crate::syntax::Cx;

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo = super::RuleInfo {
    name: "constant_fold",
    category: crate::config::Category::Compatibility,
    summary: "a constant expression other Jai compilers fold differently (`cast(float64) cast(float32) 724.301127`)",
    check,
    scope: super::Scope::Procedure,
};

pub(crate) fn check(cx: &Cx, out: &mut Vec<Finding>) {
    let types = &cx.compiler.ty.types;

    super::walk_typed(cx, &mut |n, _| {
        let Some(e) = n.expr() else {
            return;
        };

        match &e.kind {
            // `cast(float64) cast(float32) <constant>`
            E::Cast {
                ty: Some(_),
                value: inner,
                ..
            } if cx.ty(e) == Some(TypeId::F64)
                && cx.constant(e)
                && let E::Cast {
                    ty: Some(_),
                    value,
                    ..
                } = &inner.kind
                && cx.ty(inner) == Some(TypeId::F32)
                && cx.constant(value)
                && number(value).is_none_or(|v| f64::from(v as f32).to_bits() != v.to_bits()) =>
            {
                out.push(super::finding(
                    e.span,
                    "a constant cast to `float32` and back to `float64`: other Jai compilers fold it without the `float32` rounding".into(),
                    Some("write the rounded value, or cast a variable".into()),
                ));
            }
            // A narrow signed constant compared with a negative number.
            E::Binary(
                BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge,
                a,
                b,
            ) => {
                let narrow = |x: &Expr| {
                    !matches!(x.kind, E::Int(..) | E::Unary(..))
                        && cx.constant(x)
                        && cx
                            .ty(x)
                            .and_then(|t| types.int_info(t))
                            .is_some_and(|(bits, signed)| signed && bits < 64)
                };
                let negative = |x: &Expr| super::int_literal(x).is_some_and(|v| v < 0);

                if narrow(a) && negative(b) || narrow(b) && negative(a) {
                    out.push(super::finding(
                        e.span,
                        "a narrow signed constant compared with a negative number: other Jai compilers evaluate this as false".into(),
                        Some("compare a variable, or cast the number to the constant's type".into()),
                    ));
                }
            }
            // `-(x >> n)` of a constant.
            E::Unary(UnOp::Neg, inner)
                if matches!(
                    &inner.kind,
                    E::Binary(BinOp::Shl | BinOp::Shr | BinOp::Rotl | BinOp::Rotr, value, _)
                        if !matches!(value.kind, E::Int(..) | E::Unary(..))
                ) && cx.constant(inner)
                    && cx
                        .ty(inner)
                        .and_then(|t| types.int_info(t))
                        .is_some_and(|(_, signed)| signed) =>
            {
                out.push(super::finding(
                    e.span,
                    "a negated shift or rotation of a signed constant: other Jai compilers reject this".into(),
                    Some("give the shifted value a name first, or write the result".into()),
                ));
            }
            _ => {}
        }
    });
}

/// The value of a number literal, possibly negated.
fn number(e: &Expr) -> Option<f64> {
    match &e.kind {
        E::Float(v, ..) => Some(*v),
        E::Int(v, ..) => Some(v.get() as f64),
        E::Unary(UnOp::Neg, inner) => number(inner).map(|v| -v),
        E::Unary(UnOp::Plus, inner) => number(inner),
        _ => None,
    }
}
