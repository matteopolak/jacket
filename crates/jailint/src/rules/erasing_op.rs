//! `erasing_op`: `x * 0`, `x & 0`, `x % 1`.
//!
//! The result is `0` whatever `x` is, so `x` might as well not be there. Usually the literal is
//! wrong (`x * 0` for `x * 10`, `flags & 0` for `flags & MASK`), or the code is a leftover.
//!
//! Fires when an integer operation with a non-constant integer operand is `0` for every value
//! of it: `x * 0`, `0 * x`, `x & 0`, `0 & x`, `x % 1`, `0 % x`, `0 / x`, `0 << x`, `0 >> x`.
//! Inside an index or an array literal (`m[0 * 4 + 1]`, lining up with neighbouring rows) it
//! is left alone.
use super::{finding, int_literal, op_text, pure, suggesting};
use crate::syntax::Cx;
use crate::{Edit, Finding};
use jaic::ast::walk::{Node, walk};
use jaic::ast::{BinOp, Expr, ExprKind as E};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo = super::RuleInfo {
    name: "erasing_op",
    category: crate::config::Category::Suspicious,
    summary: "an operation that is always `0` (`x * 0`, `x & 0`)",
    check,
    scope: super::Scope::Procedure,
    fades: false,
};

pub(crate) fn check(cx: &Cx, out: &mut Vec<Finding>) {
    for p in cx.checked_procs() {
        if !p.typed() {
            continue;
        }

        walk(&p.body.stmts, &mut |n, chain| {
            let Some(e) = n.expr() else {
                return true;
            };
            let E::Binary(op, a, b) = &e.kind else {
                return true;
            };
            let (la, lb) = (int_literal(a), int_literal(b));
            let erased = match op {
                BinOp::Mul | BinOp::BitAnd if lb == Some(0) => a,
                BinOp::Mul | BinOp::BitAnd if la == Some(0) => b,
                BinOp::Rem if lb == Some(1) => a,
                BinOp::Rem | BinOp::Div | BinOp::Shl | BinOp::Shr if la == Some(0) => b,
                _ => return true,
            };
            let types = &cx.compiler.ty.types;

            if !cx.ty(erased).is_some_and(|t| types.is_integer(t))
                || cx.constant(erased)
                || chain.iter().any(|n| {
                    matches!(
                        n,
                        Node::Expr(Expr {
                            kind: E::Index(..) | E::ArrayLit { .. },
                            ..
                        })
                    )
                })
            {
                return true;
            }

            let written = cx.whole_src(e).trim();
            let message = format!("`{written}` is always `0`");
            let help = format!(
                "`{}` with this literal erases `{}`: was another value meant?",
                op_text(*op),
                cx.whole_src(erased).trim()
            );

            out.push(if pure(erased) {
                suggesting(
                    e.span,
                    message,
                    help,
                    "write the `0` it always is",
                    vec![Edit {
                        start: e.span.start as usize,
                        end: e.span.end as usize,
                        text: "0".into(),
                    }],
                )
            } else {
                finding(e.span, message, Some(help))
            });
            true
        });
    }
}
