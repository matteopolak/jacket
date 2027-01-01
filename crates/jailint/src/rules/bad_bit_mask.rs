//! `bad_bit_mask`: `(x & 4) == 1`, `(x | 2) == 0`: a mask test that can never match.
//!
//! `x & mask` has only bits that are in `mask`, so comparing it with a constant that has a bit
//! outside the mask is always false (and `!=` always true). Likewise `x | mask` always has the
//! bits of `mask`, so it cannot equal a constant that lacks one of them. The typical cause is
//! a wrong constant (`(flags & 4) == 1` meant `== 4`, or `!= 0`) or the wrong operator.
//!
//! Fires on `==` and `!=` between a non-constant integer expression `x & c` or `x | c` (the
//! other operand of the operator an integer literal) and a non-negative integer literal. The
//! editor offers to write the answer.
use jaic::ast::walk::Node;
use jaic::ast::{BinOp, ExprKind as E};

use super::{int_literal, replacing};
use crate::Finding;
use crate::walk::{At, Kind, Rule, Typed};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo<super::Check> = super::RuleInfo {
    name: "bad_bit_mask",
    check: super::Check::nodes::<BadBitMask>(),
    scope: super::Scope::Procedure,
};

#[derive(Default)]
struct BadBitMask;

impl Rule for BadBitMask {
    type Code = Typed;

    const ON: &'static [Kind] = &[Kind::Binary];

    fn node<'a>(&mut self, at: &At<'_, 'a>, node: Node<'a>, out: &mut Vec<Finding>) {
        let cx = at.cx;
        let types = &cx.compiler.ty.types;

        let Some(e) = node.expr() else {
            return;
        };
        let E::Binary(cmp @ (BinOp::Eq | BinOp::Ne), a, b) = &e.kind else {
            return;
        };
        let (masked, k) = match (int_literal(a), int_literal(b)) {
            (None, Some(k)) => (&**a, k),
            (Some(k), None) => (&**b, k),
            _ => return,
        };
        let E::Binary(op @ (BinOp::BitAnd | BinOp::BitOr), x, y) = &masked.kind else {
            return;
        };
        let (x, c) = match (int_literal(x), int_literal(y)) {
            (None, Some(c)) => (&**x, c),
            (Some(c), None) => (&**y, c),
            _ => return,
        };

        if k < 0 || c < 0 || cx.constant(x) || !cx.ty(x).is_some_and(|t| types.is_integer(t)) {
            return;
        }

        let impossible = match op {
            BinOp::BitAnd => k & !c != 0,
            _ => c & !k != 0,
        };

        if !impossible {
            return;
        }

        let always = *cmp == BinOp::Ne;
        let shown = cx.whole_src(e).trim();
        let why = if *op == BinOp::BitAnd {
            format!("`& {c}` leaves only the bits of {c}, and {k} has others")
        } else {
            format!("`| {c}` always sets the bits of {c}, and {k} lacks some of them")
        };

        out.push(replacing(
            e.span,
            format!("`{shown}` is always `{always}`: {why}"),
            "compare with the mask itself (`(x & m) == m`) or test for non-zero".into(),
            cx.whole(e),
            always.to_string(),
            false,
        ));
    }
}
