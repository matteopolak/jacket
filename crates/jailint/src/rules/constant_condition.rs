//! `constant_condition`: an `if` or `while` whose condition the compiler can show always has
//! the same value, so one branch never runs.
//!
//! ```jai
//! if count > 10 {
//!     if count < 5 { ... }      // never: `count` is at least 11 here
//! }
//! ```
//!
//! The compiler already works out which code can never run (the editor fades it, see
//! `jaic::sema::reachability` and `jaic::ide::values`): from the range of values each operand can take, from what an
//! enclosing test narrowed, and from the width of each type. This rule reports the test behind
//! such a branch. It adds no analysis of its own; where the compiler is unsure, so is the rule.
//!
//! Left alone: conditions that are compile-time constants or combine one with `&&`/`||` (`if DEBUG`,
//! `while true`, `if flag && TARGET_OS != .WINDOWS`: written on purpose), tests inside code that is dead anyway, and comparisons with a literal that
//! `absurd_comparison` already reports.
use jaic::ast::walk::Node;
use jaic::ast::{Expr, ExprKind as E, Stmt, StmtKind as S};
use jaic::ide::interval::{self, Interval};
use jaic::source::Span;
use jaic::types::TypeKind;

use super::{finding, int_literal};
use crate::Finding;
use crate::syntax::{Cx, ProcSite};
use crate::walk::{At, Kind, Rule, Typed};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo<super::Check> = super::RuleInfo {
    name: "constant_condition",
    check: super::Check::nodes::<ConstantCondition>(),
    scope: super::Scope::Procedure,
};

#[derive(Default)]
struct ConstantCondition {
    /// The dead runs of the procedure at hand.
    dead: Vec<Span>,
}

impl Rule for ConstantCondition {
    type Code = Typed;

    const ON: &'static [Kind] = &[Kind::Procedure, Kind::If, Kind::While];

    fn procedure<'a>(&mut self, cx: &Cx<'a>, p: &ProcSite<'a>, _out: &mut Vec<Finding>) {
        self.dead.clear();

        let Some(ide) = cx.compiler.ed.facts() else {
            return;
        };
        // The runs of this body every analysis of it found dead.
        let evals = ide.evals_of(p.body.span);

        self.dead.extend(
            ide.dead_run_sites()
                .filter(|((body, _), n)| *body == p.body.span && Some(*n) == evals)
                .map(|((_, run), _)| run),
        );
    }

    fn node<'a>(&mut self, at: &At<'_, 'a>, node: Node<'a>, out: &mut Vec<Finding>) {
        let cx = at.cx;

        let Some(s) = node.stmt() else {
            return;
        };
        let covers =
            |outer: Span, inner: Span| outer.start <= inner.start && inner.end <= outer.end;
        // Dead already, itself or what holds it: the report belongs to whatever made it so.
        let already = at
            .up
            .iter()
            .filter_map(|n| n.stmt())
            .chain([s])
            .any(|s| self.dead.iter().any(|&run| covers(run, s.span)));

        if self.dead.is_empty() || already {
            return;
        }

        let (cond, then, other) = match &s.kind {
            S::If {
                cond,
                then_branch,
                else_branch,
            } => (&**cond, &**then_branch, else_branch.as_deref()),
            S::While(w) => (&w.cond, &*w.body, None),
            _ => return,
        };

        if constant_part(cx, cond) || decided_by_type(cx, cond) {
            return;
        }

        let never = |branch: &Stmt| self.dead.contains(&contents(branch));
        let (value, what) = if never(then) {
            (false, "the code it guards never runs")
        } else if other.is_some_and(never) {
            (true, "its `else` never runs")
        } else {
            return;
        };

        out.push(finding(
            cond.span,
            format!("this condition is always `{value}`"),
            Some(format!(
                "{what}: the values its operands can take here decide it; remove the test or fix the logic around it"
            )),
        ));
    }
}

/// `cond` is a compile-time constant, or a `&&`/`||` with one as an operand: the target or a
/// build setting decides it, so it is constant only on some builds.
fn constant_part(cx: &Cx, cond: &Expr) -> bool {
    if cx.constant(cond) || matches!(cond.kind, E::Bool(_)) {
        return true;
    }

    match &cond.kind {
        E::Binary(jaic::ast::BinOp::And | jaic::ast::BinOp::Or, a, b) => {
            constant_part(cx, a) || constant_part(cx, b)
        }
        _ => false,
    }
}

/// What the compiler marks dead when a branch never runs: the statements of a block, without
/// its braces.
fn contents(branch: &Stmt) -> Span {
    match &branch.kind {
        S::Block(b) => match (b.stmts.first(), b.stmts.last()) {
            (Some(first), Some(last)) => first.span.to(last.span),
            _ => branch.span,
        },
        _ => branch.span,
    }
}

/// `u >= 0` and the like: the type alone decides them, and `absurd_comparison` says so.
fn decided_by_type(cx: &Cx, cond: &Expr) -> bool {
    let E::Binary(op, a, b) = &cond.kind else {
        return false;
    };
    let (value, literal) = match (int_literal(a), int_literal(b)) {
        (None, Some(c)) => (a, c),
        (Some(c), None) => (b, c),
        _ => return false,
    };
    let Some(ty) = cx.ty(value) else {
        return false;
    };
    let TypeKind::Int {
        bits,
        signed,
    } = *cx.compiler.ty.types.kind(ty)
    else {
        return false;
    };
    let Some(range) = Interval::of_type(bits, signed) else {
        return false;
    };
    let (x, y) = if int_literal(a).is_some() {
        (Interval::point(literal), range)
    } else {
        (range, Interval::point(literal))
    };

    interval::compare(*op, x, y).is_some()
}
