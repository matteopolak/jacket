//! `float_equality`: `a == b` or `a != b` between two computed floats.
//!
//! Rounding makes results that are equal on paper differ in the last bits (`0.1 + 0.2 !=
//! 0.3`), so exact comparison of computed values is fragile. Compare the difference with a
//! tolerance instead.
//!
//! Comparisons with a constant (`x == 0`, `t != 1.0`, `v == NAN_SENTINEL`) are not reported:
//! testing for an exact value that was stored is a common, correct use. Neither are `x != x`
//! (the NaN test) or comparisons inside `operator ==` and friends. Off by default
//! (`allow`): "did this value change" checks (`if new != old`) compare exactly on purpose.
use jaic::ast::walk::Node;
use jaic::ast::{BinOp, ExprKind as E};

use crate::Finding;
use crate::walk::{At, Kind, Rule, Typed};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo<super::Check> = super::RuleInfo {
    name: "float_equality",
    check: super::Check::nodes::<FloatEquality>(),
    scope: super::Scope::Procedure,
};

#[derive(Default)]
struct FloatEquality;

impl Rule for FloatEquality {
    type Code = Typed;

    const ON: &'static [Kind] = &[Kind::Binary];

    fn node<'a>(&mut self, at: &At<'_, 'a>, node: Node<'a>, out: &mut Vec<Finding>) {
        let cx = at.cx;

        // An equality operator compares exactly by definition.
        if at.procedure.is_some_and(|p| p.header.operator.is_some()) {
            return;
        }

        let Some(e) = node.expr() else {
            return;
        };
        let E::Binary(BinOp::Eq | BinOp::Ne, a, b) = &e.kind else {
            return;
        };
        let float =
            |x| cx.ty(x).is_some_and(|t| cx.compiler.ty.types.is_float(t)) && !cx.constant(x);
        // `x != x` is the NaN test.
        let same = cx.same_tokens(a, b);

        if float(a) && float(b) && !same {
            out.push(Finding {
                secondary: Vec::new(),
                start: e.span.start as usize,
                end: e.span.end as usize,
                message: "comparing floats for exact equality".into(),
                label: None,
                help: Some(
                    "compare the difference with a tolerance: `abs(a - b) < epsilon`".into(),
                ),
                fix: None,
                strict: false,
            });
        }
    }
}
