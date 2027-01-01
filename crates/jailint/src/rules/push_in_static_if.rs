//! `push_in_static_if`: a scoped push directly in an `#if` arm, outside any `{ }` block.
//!
//! `#if` adds no scope, so the push lasts to the end of the enclosing block or procedure,
//! not to the end of the arm:
//!
//! ```jai
//! #if USE_ARENA {
//!     push_allocator(arena_allocator);    // still in effect after the `#if`
//! }
//! work();
//! ```
//!
//! Fires on a call of a macro inferred to change the context (a macro that
//! changes the context and restores it with a backtick `defer`: the library's
//! `push_allocator` has this effect; the body of a program's own macro is checked too), and on
//! `push_context,defer_pop`, when it is a direct statement of an `#if` or `#else` arm, or of a
//! `case` of an `#if ==`. A push in a nested `{ }` block of the arm is scoped by the block and
//! stays quiet, as does a push outside any `#if`.
use jaic::ast::walk::Node;
use jaic::ast::{ExprKind as E, Stmt, StmtKind as S};

use super::effects::{self, Effect};
use crate::Finding;
use crate::syntax::Cx;
use crate::walk::{At, Checked, Kind, Rule};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo<super::Check> = super::RuleInfo {
    name: "push_in_static_if",
    check: super::Check::nodes::<PushInStaticIf>(),
    scope: super::Scope::Procedure,
};

#[derive(Default)]
struct PushInStaticIf;

impl Rule for PushInStaticIf {
    type Code = Checked;

    const ON: &'static [Kind] = &[Kind::Stmt];

    fn node<'a>(&mut self, at: &At<'_, 'a>, node: Node<'a>, out: &mut Vec<Finding>) {
        let cx = at.cx;
        let arms: Vec<&Stmt> = match node.stmt().map(|s| &s.kind) {
            Some(S::StaticIf(arm)) => arm.then_branch.iter().chain(&arm.else_branch).collect(),
            // Each `case` of an `#if ==` is an arm.
            Some(S::StaticSwitch(switch)) => switch.cases.iter().flat_map(|c| &c.body).collect(),
            _ => return,
        };

        for s in arms {
            if at.checked(s.span) && pushes(cx, s) {
                out.push(Finding {
                    start: s.span.start as usize,
                    end: s.span.end as usize,
                    message: "this push lasts until the end of the enclosing procedure, not the end of the `#if` arm"
                        .into(),
                    help: Some(
                        "wrap it and the code it covers in a `{ }` block, or move it out of the `#if`"
                            .into(),
                    ),
                    ..Finding::default()
                });
            }
        }
    }
}

/// The statement pushes something that is restored when the enclosing scope ends.
fn pushes(cx: &Cx, s: &Stmt) -> bool {
    match &s.kind {
        S::PushContextDefer(push) => !push.backtick,
        S::Expr(e) => match &e.kind {
            E::Call {
                callee, ..
            } => effects::calls(cx, callee, Effect::PushContext),
            _ => false,
        },
        _ => false,
    }
}
