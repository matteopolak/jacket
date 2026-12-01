//! `float_literal_digits`: a float literal with nine or more significant digits, used as a `float32`.
//!
//! A `float32` declaration, assignment or operand makes an untyped float literal a `float32`,
//! rounding it: `f: float32 = 724.301127;` holds `724.30115`. Other Jai compilers make a literal
//! with nine or more significant digits a `float64` that cannot narrow, so they reject the first
//! and compute `f32_value * 724.301127` in `float64`. For code that must build the same way
//! everywhere, write at most eight significant digits, or cast: `cast(float32) 724.301127`.
//!
//! Significant digits are every digit of the whole part after its leading zeros, and the
//! fractional digits before trailing zeros (below one, after the leading zeros as well), so
//! `16777216.0` has eight and `0.000000001` one. Fires on a decimal literal with nine or more
//! that is the value of a declaration typed `float32` or `float`, of an assignment to a
//! `float32`, or an operand of `+ - * /` beside a `float32`. `0h` literals are skipped. Off by
//! default (`compatibility`).
use jaic::ast::walk::Node;
use jaic::ast::{AssignOp, BinOp, Expr, ExprKind as E, StmtKind as S, UnOp};
use jaic::types::TypeId;

use crate::Finding;
use crate::syntax::Cx;

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo = super::RuleInfo {
    name: "float_literal_digits",
    category: crate::config::Category::Compatibility,
    summary: "a float literal with nine or more significant digits used as a `float32` (`f: float32 = 724.301127;`)",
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
        let text = cx.src(e.span);

        if text.starts_with("0h") || text.starts_with("0H") || !value.is_finite() {
            return;
        }

        if significant_digits(text) >= 9 && ends_up_float32(cx, e, chain) {
            out.push(super::finding(
                e.span,
                format!(
                    "`{text}` has nine or more significant digits: other Jai compilers make it a `float64` that cannot be a `float32` here"
                ),
                Some("write at most eight significant digits, or cast: `cast(float32) ...`".into()),
            ));
        }
    });
}

/// The significant digits of a decimal float literal's spelling: the whole part without its
/// leading zeros, then the fraction without its trailing zeros (and, when the whole part is
/// zero, without its leading zeros too). The exponent does not count.
pub(super) fn significant_digits(text: &str) -> usize {
    let mantissa = text.split(['e', 'E']).next().unwrap_or("").replace('_', "");
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((&mantissa, ""));
    let whole = whole.trim_start_matches(['-', '+']).trim_start_matches('0');
    let fraction = fraction.trim_end_matches('0');
    let fraction = if whole.is_empty() {
        fraction.trim_start_matches('0')
    } else {
        fraction
    };

    whole.len() + fraction.len()
}

/// Where the literal goes makes it a `float32`.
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
            S::Decl(d) if d.value.as_ref().is_some_and(|v| v.span == whole.span) => {
                d.ty.as_ref()
                    .is_some_and(|t| matches!(cx.src(t.span).trim(), "float32" | "float"))
            }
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
