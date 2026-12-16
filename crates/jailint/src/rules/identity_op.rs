//! `identity_op`: `x + 0`, `x * 1`, `x | 0`, `x += 0`.
//!
//! The operation leaves `x` unchanged, so it only adds noise, and it often marks an edit that
//! went wrong (`x * 1` where a scale factor was meant).
//!
//! Fires when one side is the integer literal `0` (for `|`, `^`; on the right for `+`, `-`)
//! or `1` (for `*`; on the right for `/`) and the other side is a non-constant
//! integer. `0 + x` is left alone: it reads as a base plus an offset, usually next to
//! `K + x` (`ifx mated then -INF + ply else 0 + ply`). Inside an index (`data[i * 4 + 0]`) and
//! in the elements of an array literal the `+ 0` usually lines up with neighbouring `+ 1`,
//! `+ 2`, so it is left alone too, and so are shifts by `0`: `(rgb >> 0) & 0xFF` sits beside
//! `>> 8` and `>> 16` for the same reason. The fix (drop the operation) is machine-applicable.
//!
//! A statement that only assigns the unchanged value back (`x = x + 0;`, `x *= 1;`,
//! `x <<= 0;`, `x &= ~0;`) does nothing at all, so it is reported whole and the fix removes it,
//! with its line when it stands alone. Here shifts and `0 + x` count too, since no neighbour
//! is lined up with them. The target must be side-effect free (names, members, indexing; no
//! calls), so `a[next()] += 0` is left alone.
use jaic::ast::walk::{Node, walk};
use jaic::ast::{AssignOp, BinOp, Expr, ExprKind as E, StmtKind as S, UnOp};
use jaic::source::Span;

use super::self_assignment::same_place;
use super::{
    finding, int_literal, op_text, pure, replacing, same_pure, statement_lines, statement_range,
};
use crate::syntax::{Cx, is_atom};
use crate::{Edit, Finding, Fix};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo = super::RuleInfo {
    name: "identity_op",
    category: crate::config::Category::Complexity,
    summary: "an operation that changes nothing (`x + 0`, `x * 1`)",
    check,
    scope: super::Scope::Procedure,
    fades: false,
};

pub(crate) fn check(cx: &Cx, out: &mut Vec<Finding>) {
    for p in cx.checked_procs() {
        if !p.typed() {
            continue;
        }

        // The right sides of statements reported whole: their operation is part of that finding.
        let mut covered: Vec<Span> = Vec::new();

        walk(&p.body.stmts, &mut |n, chain| {
            if let Some(s) = n.stmt() {
                // A bare `if c x += 0;` body cannot lose its statement.
                let bare_body =
                    matches!(chain.last(), Some(Node::Stmt(p)) if !matches!(p.kind, S::Block(_)));

                if !bare_body
                    && let Some((target, value)) = no_op_assignment(cx, &s.kind)
                    && cx
                        .ty(target)
                        .is_some_and(|t| cx.compiler.ty.types.is_integer(t))
                    && same_place(cx, p.header.span.start, s.span.start, target, target)
                {
                    let (start, end) = statement_range(cx, s.span);
                    let written = cx.text[start..end].trim_end_matches(';').trim_end();
                    let (from, to) = statement_lines(cx, s.span);
                    let mut found = finding(
                        s.span,
                        format!("`{written}` changes nothing"),
                        Some("remove the statement".into()),
                    );

                    found.fix = Some(Fix {
                        title: "remove the statement".into(),
                        edits: vec![Edit {
                            start: from,
                            end: to,
                            text: String::new(),
                        }],
                        machine_applicable: true,
                    });
                    out.push(found);
                    covered.extend(value);
                }

                return true;
            }

            let Some(e) = n.expr() else {
                return true;
            };

            if covered.contains(&e.span) {
                return true;
            }

            let E::Binary(op, a, b) = &e.kind else {
                return true;
            };
            let Some(kept) = identity(*op, a, b) else {
                return true;
            };
            let types = &cx.compiler.ty.types;

            if !cx.ty(kept).is_some_and(|t| types.is_integer(t))
                || cx.constant(kept)
                || cx.ty(e) != cx.ty(kept)
                || in_layout(chain)
            {
                return true;
            }

            let mut kept_text = cx.whole_src(kept).trim().to_string();

            // `(a + b + 0) * c`: the parentheses replaced still group the kept operand.
            if e.parenthesized() && !kept.parenthesized() && !is_atom(kept) {
                kept_text = format!("({kept_text})");
            }

            let written = cx.whole_src(e).trim();

            out.push(replacing(
                e.span,
                format!(
                    "`{written}` is just `{kept_text}`: `{}` with this operand changes nothing",
                    op_text(*op)
                ),
                format!("write `{kept_text}`"),
                cx.whole(e),
                kept_text,
                true,
            ));
            true
        });
    }
}

/// The operand `op` leaves unchanged, when the other is its identity literal.
fn identity<'e>(op: BinOp, a: &'e Expr, b: &'e Expr) -> Option<&'e Expr> {
    let (la, lb) = (int_literal(a), int_literal(b));

    match op {
        BinOp::Add | BinOp::BitOr | BinOp::BitXor if lb == Some(0) => Some(a),
        // `0 + x` reads as a base plus an offset, often next to `K + x`; it is left alone.
        BinOp::BitOr | BinOp::BitXor if la == Some(0) => Some(b),
        BinOp::Sub if lb == Some(0) => Some(a),
        BinOp::Mul if lb == Some(1) => Some(a),
        BinOp::Mul if la == Some(1) => Some(b),
        BinOp::Div if lb == Some(1) => Some(a),
        _ => None,
    }
}

/// Inside an index or an array literal's elements.
fn in_layout(chain: &[Node<'_>]) -> bool {
    chain.iter().any(|n| {
        matches!(
            n,
            Node::Expr(Expr {
                kind: E::Index(..) | E::ArrayLit { .. },
                ..
            })
        )
    })
}

/// A statement that stores a place's own value back: the place, and the span of the operation
/// on the right when it is written out (`x = x + 0;`), not when it is compound (`x += 0;`).
fn no_op_assignment<'e>(cx: &Cx, kind: &'e S) -> Option<(&'e Expr, Option<Span>)> {
    let S::Assign {
        op,
        lhs,
        rhs,
    } = kind
    else {
        return None;
    };
    let ([target], [value]) = (lhs.as_slice(), rhs.as_slice()) else {
        return None;
    };

    match op {
        AssignOp::Assign => {
            let E::Binary(op, a, b) = &value.kind else {
                return None;
            };
            let kept = if is_identity(*op, b) {
                a
            } else if is_left_identity(*op, a) {
                b
            } else {
                return None;
            };

            same_pure(cx, target, kept).then_some((target, Some(value.span)))
        }
        AssignOp::Op(op) => (is_identity(*op, value) && pure(target)).then_some((target, None)),
    }
}

/// `x op operand` is `x`.
fn is_identity(op: BinOp, operand: &Expr) -> bool {
    match op {
        BinOp::Add
        | BinOp::Sub
        | BinOp::BitOr
        | BinOp::BitXor
        | BinOp::Shl
        | BinOp::Shr
        | BinOp::Rotl
        | BinOp::Rotr => int_literal(operand) == Some(0),
        BinOp::Mul | BinOp::Div => int_literal(operand) == Some(1),
        BinOp::BitAnd => all_ones(operand),
        _ => false,
    }
}

/// `operand op x` is `x`, for the operators that commute.
fn is_left_identity(op: BinOp, operand: &Expr) -> bool {
    match op {
        BinOp::Add | BinOp::BitOr | BinOp::BitXor => int_literal(operand) == Some(0),
        BinOp::Mul => int_literal(operand) == Some(1),
        BinOp::BitAnd => all_ones(operand),
        _ => false,
    }
}

/// `~0`: every bit set.
fn all_ones(e: &Expr) -> bool {
    matches!(&e.kind, E::Unary(UnOp::BitNot, inner) if int_literal(inner) == Some(0))
}
