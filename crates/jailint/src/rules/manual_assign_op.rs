//! `manual_assign_op`: `total = total + x;` → `total += x;`.
//!
//! The compound form names the target once, so a long target (`state.players[i].score`) cannot
//! be misspelled on one side, and the reader sees at once that the value is updated in place.
//!
//! Fires on `a = a OP b` for the arithmetic and bitwise operators that have a compound form,
//! when the target is a side-effect-free expression (names, member paths, indexing; no calls)
//! of a number type, spelled the same on both sides, and `a OP b` has the target's type (so the
//! compound form converts nothing differently). For `+`, `*`, `&`, `|` and `^` on integers,
//! `a = b OP a` is reported too, when `b` has no side effects (`a = f() + a` reads `a` after
//! `f` ran, `a += f()` before). The fix is machine-applicable.
use jaic::ast::walk::Node;
use jaic::ast::{AssignOp, BinOp, ExprKind as E, StmtKind as S};

use super::{op_text, pure, replacing};
use crate::Finding;
use crate::walk::{At, Kind, Rule, Typed};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo<super::Check> = super::RuleInfo {
    name: "manual_assign_op",
    check: super::Check::nodes::<ManualAssignOp>(),
    scope: super::Scope::Procedure,
};

#[derive(Default)]
struct ManualAssignOp;

impl Rule for ManualAssignOp {
    type Code = Typed;

    const ON: &'static [Kind] = &[Kind::Assign];

    fn node<'a>(&mut self, at: &At<'_, 'a>, node: Node<'a>, out: &mut Vec<Finding>) {
        let cx = at.cx;

        let Some(s) = node.stmt() else {
            return;
        };
        let S::Assign {
            op: AssignOp::Assign,
            lhs,
            rhs,
        } = &s.kind
        else {
            return;
        };
        let ([target], [value]) = (lhs.as_slice(), rhs.as_slice()) else {
            return;
        };
        let E::Binary(op, a, b) = &value.kind else {
            return;
        };

        if !matches!(
            op,
            BinOp::Add
                | BinOp::Sub
                | BinOp::Mul
                | BinOp::Div
                | BinOp::Rem
                | BinOp::BitAnd
                | BinOp::BitOr
                | BinOp::BitXor
                | BinOp::Shl
                | BinOp::Shr
        ) || !pure(target)
        {
            return;
        }

        let types = &cx.compiler.ty.types;
        let Some(ty) = cx.ty(target) else {
            return;
        };

        if !(types.is_integer(ty) || types.is_float(ty)) || cx.ty(value) != Some(ty) {
            return;
        }

        let same = |e: &jaic::ast::Expr| cx.same_tokens(target, e);
        let commutes = matches!(
            op,
            BinOp::Add | BinOp::Mul | BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor
        ) && types.is_integer(ty);
        let other = if same(a) {
            b
        } else if commutes && same(b) && pure(a) {
            a
        } else {
            return;
        };
        let target_text = cx.whole_src(target).trim();
        let other_text = cx.whole_src(other).trim();
        let replacement = format!("{target_text} {}= {other_text}", op_text(*op));
        let (start, end) = cx.whole(value);
        let help = format!("write `{replacement}`");

        out.push(replacing(
            s.span,
            format!(
                "`{target_text}` is updated with `{}` spelled out",
                op_text(*op)
            ),
            help,
            (cx.whole(target).0, end.max(start)),
            replacement,
            true,
        ));
    }
}
