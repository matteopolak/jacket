//! `int_float_comparison`: a comparison of an integer-typed value with a float-typed value
//! (`count < limit` with `count: s64` and `limit: float32`).
//!
//! jaic converts the integer to float, as arithmetic does (`1.5 + count`). Other Jai compilers
//! reject the comparison. For code that must build the same way everywhere, convert one side
//! first: `cast(float) count < limit`.
//!
//! Fires on `==`, `!=`, `<`, `<=`, `>` and `>=` when one operand is an integer and the other a
//! float, by the checked types. An operand that is a literal (`x < 2.0`) or a named constant
//! takes its type from the other side and is not looked at. Off by default (`compatibility`).
use jaic::ast::{BinOp, Expr, ExprKind as E};

use crate::Finding;
use crate::syntax::Cx;

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo = super::RuleInfo {
    name: "int_float_comparison",
    category: crate::config::Category::Compatibility,
    summary: "a comparison of an integer with a float (`count < limit`)",
    check,
    scope: super::Scope::Procedure,
};

pub(crate) fn check(cx: &Cx, out: &mut Vec<Finding>) {
    super::walk_typed(cx, &mut |n, _| {
        let Some(e) = n.expr() else {
            return;
        };
        let E::Binary(BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge, a, b) =
            &e.kind
        else {
            return;
        };
        let types = &cx.compiler.ty.types;
        let concrete = |x: &Expr| {
            (!cx.constant(x) || matches!(x.kind, E::Cast { .. }))
                .then(|| cx.ty(x))
                .flatten()
        };
        let (Some(ta), Some(tb)) = (concrete(a), concrete(b)) else {
            return;
        };

        if types.is_integer(ta) && types.is_float(tb) || types.is_float(ta) && types.is_integer(tb)
        {
            out.push(super::finding(
                e.span,
                "comparing an integer with a float: other Jai compilers reject this".into(),
                Some("convert one side first: `cast(float) count < limit`".into()),
            ));
        }
    });
}
