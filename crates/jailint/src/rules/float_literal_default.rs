//! `float_literal_default`: `x := 2.5;`, a variable whose type comes from a float literal.
//!
//! An untyped float literal with nothing around it to type it is a `float64`, so `x := 2.5;`
//! declares a `float64`. Other Jai compilers make a literal with seven or fewer significant
//! digits a `float32` there, so the same declaration has another type, passes where a `float`
//! is wanted, and computes with less precision. For code that must build the same way
//! everywhere, write the type: `x: float = 2.5;` or `x: float64 = 2.5;`.
//!
//! Fires on the literal value of a variable declaration with no type (`x := 2.5;`, `x := -0.5;`)
//! when the literal has seven or fewer significant digits. `0h` literals are skipped: their
//! width sets their type everywhere. Off by default (`compatibility`).
use jaic::ast::walk::walk;
use jaic::ast::{DeclKind, ExprKind as E, StmtKind as S, UnOp};

use crate::Finding;
use crate::syntax::Cx;

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo = super::RuleInfo {
    name: "float_literal_default",
    category: crate::config::Category::Compatibility,
    summary: "`x := 2.5;`, a variable typed by a float literal, which is `float64` here and `float32` elsewhere",
    check,
    scope: super::Scope::Procedure,
};

pub(crate) fn check(cx: &Cx, out: &mut Vec<Finding>) {
    if cx.generated() {
        return;
    }

    // A walk of the file can reach procedure bodies that the loop over `cx.procs` visits again.
    let mut seen = jaic::fxhash::HashSet::default();
    let mut visit = |stmts: &[jaic::ast::Stmt]| {
        walk(stmts, &mut |n, _| {
            let Some(s) = n.stmt() else {
                return true;
            };
            let S::Decl(d) = &s.kind else {
                return true;
            };

            if d.kind != DeclKind::Var || d.ty.is_some() {
                return true;
            }

            let Some(mut value) = d.value.as_ref() else {
                return true;
            };

            while let E::Unary(UnOp::Neg | UnOp::Plus, inner) = &value.kind {
                value = inner;
            }

            if !matches!(value.kind, E::Float(..)) {
                return true;
            }

            let text = cx.src(value.span);

            if text.starts_with("0h") || text.starts_with("0H") {
                return true;
            }

            if super::float_literal_digits::significant_digits(text) <= 7
                && seen.insert((value.span.start, value.span.end))
            {
                out.push(super::finding(
                    value.span,
                    format!(
                        "`{text}` makes this variable a `float64`; other Jai compilers make it a `float32`"
                    ),
                    Some("write the type: `x: float = ...` or `x: float64 = ...`".into()),
                ));
            }

            true
        });
    };

    visit(cx.stmts);

    for p in cx.checked_procs() {
        visit(&p.body.stmts);
    }
}
