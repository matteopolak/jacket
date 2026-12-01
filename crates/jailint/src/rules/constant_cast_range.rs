//! `constant_cast_range`: a constant cast that other Jai compilers reject as out of range.
//!
//! ```jai
//! a: u16 = cast,trunc(u8) (cast(s32) -8);    // low byte 248
//! b := cast(s64) (-9223372036854775808);     // the smallest s64
//! ```
//!
//! jaic keeps the low bits for `cast,trunc` and `cast,no_check`, and applies the minus before the
//! range check of a cast. Other Jai compilers range-check a constant operand in those casts too,
//! so a negative constant cast to an unsigned type is an error, and so is `cast(s64)` of the
//! smallest `s64` written as a negated literal. Write the value the cast produces
//! (`cast(u8) 248`), or cast a variable.
//!
//! Fires on `cast,trunc` or `cast,no_check` of a negative constant (an integer literal or a
//! signed cast of one) to an unsigned integer type, and on a plain `cast(s64)` of
//! `-9223372036854775808`. Off by default (`compatibility`).
use jaic::ast::{Expr, ExprKind as E, UnOp};

use crate::Finding;
use crate::syntax::{Cx, Recorded};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo = super::RuleInfo {
    name: "constant_cast_range",
    category: crate::config::Category::Compatibility,
    summary: "a constant cast other Jai compilers range-check (`cast,trunc(u8)` of a negative constant)",
    check,
    scope: super::Scope::Procedure,
};

pub(crate) fn check(cx: &Cx, out: &mut Vec<Finding>) {
    super::walk_typed(cx, &mut |n, _| {
        let Some(e) = n.expr() else {
            return;
        };
        let E::Cast {
            ty: Some(_),
            value,
            flags,
        } = &e.kind
        else {
            return;
        };
        let Some(c) = cx.compiler.cast_fact(e.span).filter(|c| !c.conflicting) else {
            return;
        };
        let types = &cx.compiler.ty.types;
        let target = types.int_info(c.target);

        if (flags.truncate || flags.no_check)
            && target.is_some_and(|(_, signed)| !signed)
            && negative(value)
        {
            let how = if flags.truncate {
                "trunc"
            } else {
                "no_check"
            };

            out.push(super::finding(
                e.span,
                format!(
                    "`cast,{how}` of a negative constant to an unsigned type: other Jai compilers range-check it and reject it"
                ),
                Some("write the resulting value, or cast a variable".into()),
            ));
        } else if !flags.truncate
            && !flags.no_check
            && !flags.force
            && target == Some((64, true))
            && super::int_literal(value) == Some(i128::from(i64::MIN))
        {
            out.push(super::finding(
                e.span,
                "`cast(s64)` of `-9223372036854775808`: other Jai compilers range-check the literal before the minus and reject it".into(),
                Some("write the value without a cast: `x: s64 = -9223372036854775808;`".into()),
            ));
        }
    });
}

/// A negative integer literal, or a signed cast of one.
fn negative(e: &Expr) -> bool {
    match &e.kind {
        E::Cast {
            ty: Some(_),
            value,
            ..
        } => negative(value),
        E::Unary(UnOp::Neg, inner) => matches!(inner.kind, E::Int(v, ..) if v.get() != 0),
        _ => false,
    }
}
