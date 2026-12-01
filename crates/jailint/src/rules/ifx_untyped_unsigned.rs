//! `ifx_untyped_unsigned`: `ifx c then 1 else 0` whose value goes into an unsigned integer.
//!
//! When both arms are integer literals, jaic gives the `ifx` the type of its target, so
//! `a: u32 = ifx c 1 else 0;` works. Other Jai compilers type the arms as `s64` first and reject
//! the conversion to an unsigned type. Cast an arm (`cast(u32) 1`) to give the `ifx` its type.
//!
//! Fires on an `ifx` with an `else` whose arms are both integer literals and whose checked type
//! is unsigned. Off by default (`compatibility`).
use jaic::ast::ExprKind as E;

use crate::Finding;
use crate::syntax::Cx;

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo = super::RuleInfo {
    name: "ifx_untyped_unsigned",
    category: crate::config::Category::Compatibility,
    summary: "`ifx c 1 else 0` with two integer literals, used as an unsigned integer",
    check,
    scope: super::Scope::Procedure,
};

pub(crate) fn check(cx: &Cx, out: &mut Vec<Finding>) {
    super::walk_typed(cx, &mut |n, _| {
        let Some(e) = n.expr() else {
            return;
        };
        let E::Ifx {
            then_value: Some(a),
            else_value: Some(b),
            is_static: false,
            ..
        } = &e.kind
        else {
            return;
        };

        if super::int_literal(a).is_none() || super::int_literal(b).is_none() {
            return;
        }

        let types = &cx.compiler.ty.types;

        if cx
            .ty(e)
            .and_then(|t| types.int_info(t))
            .is_some_and(|(_, signed)| !signed)
        {
            out.push(super::finding(
                e.span,
                "an `ifx` of two integer literals used as an unsigned integer: other Jai compilers reject this".into(),
                Some("cast an arm to the target type: `ifx c cast(u32) 1 else 0`".into()),
            ));
        }
    });
}
