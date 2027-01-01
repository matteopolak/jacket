//! `unconditional_recursion`: a procedure that calls itself on every path, so it never returns.
//!
//! ```jai
//! free :: (pool: *Pool) {
//!     array_free(pool.idle);
//!     free(pool);                // the call that was meant to release the memory is this one
//! }
//! ```
//!
//! This usually comes from a rename: a procedure named `free` that ends in `free(pool)` meant
//! the library's `free` for a plain pointer, and `pool` now picks the procedure being written.
//! Which procedure a call reaches is the compiler's choice among the overloads of the name, so
//! `free(cast(*void) pool)` is a different call and is left alone.
//!
//! Fires when the first statement that cannot be skipped is a call to the procedure itself in a
//! place that always runs: nothing before it returns, and for an `if` both branches must do so.
//! A `push_context` block and the compiled arm of a constant `#if` always run. A call under
//! `&&`, `||`, an `ifx` branch, a loop body, a `switch` case or a nested procedure
//! does not count, and neither does a procedure with a condition that could end the recursion.
//! Polymorphic procedures and macros are not checked.
use jaic::ast::walk::{Node, walk_node};
use jaic::ast::{BinOp, Expr, ExprKind as E, Stmt, StmtKind as S};
use jaic::source::Span;

use super::paths::compiled_arm;
use super::{any_stmt, callee_procs, finding};
use crate::Finding;
use crate::syntax::{Cx, ProcSite};
use crate::walk::{Kind, Rule, Typed};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo<super::Check> = super::RuleInfo {
    name: "unconditional_recursion",
    check: super::Check::nodes::<UnconditionalRecursion>(),
    scope: super::Scope::Procedure,
};

#[derive(Default)]
struct UnconditionalRecursion;

impl Rule for UnconditionalRecursion {
    type Code = Typed;

    const ON: &'static [Kind] = &[Kind::Procedure];

    fn procedure<'a>(&mut self, cx: &Cx<'a>, p: &ProcSite<'a>, out: &mut Vec<Finding>) {
        let Some([name]) = p.decl.map(|d| d.names.as_slice()) else {
            return;
        };
        let name = name.name;

        // A procedure that never mentions its own name cannot call itself by it.
        if !any_stmt_expr(&p.body.stmts, &mut |e| names_call(e, name)) {
            return;
        }

        let Some(me) = cx
            .compiler
            .pr
            .procs
            .iter()
            .position(|q| q.lit.header.span == p.header.span)
        else {
            return;
        };
        let me = jaic::sema::ProcId(me as u32);
        let mut at = None;

        if always_calls(cx, me, &p.body.stmts, &mut at)
            && let Some(span) = at
        {
            out.push(finding(
                span,
                format!("`{name}` calls itself on every path, so it never returns"),
                Some(
                    "if a different procedure was meant, give the call an argument that selects it \
                     (`free(cast(*void) p)`); otherwise end the recursion with a condition"
                        .into(),
                ),
            ));
        }
    }
}

/// Whether `e` calls something spelled `name`.
fn names_call(e: &Expr, name: jaic::intern::Sym) -> bool {
    let E::Call {
        callee, ..
    } = &e.kind
    else {
        return false;
    };

    match &callee.kind {
        E::Ident(n, _) => *n == name,
        E::Member(_, n, _) => n.name == name,
        _ => false,
    }
}

/// Some expression inside `stmts` (nested procedures not entered) satisfies `f`.
fn any_stmt_expr(stmts: &[Stmt], f: &mut dyn FnMut(&Expr) -> bool) -> bool {
    let mut found = false;
    let mut stack = Vec::new();

    for s in stmts {
        walk_node(Node::Stmt(s), &mut stack, &mut |n, _| {
            if !found
                && let Node::Expr(e) = n
                && f(e)
            {
                found = true;
            }

            !found
        });
    }

    found
}

/// Whether every path through `stmts` reaches a call to `me` before it can return, recording the
/// first such call in `at`.
fn always_calls(cx: &Cx, me: jaic::sema::ProcId, stmts: &[Stmt], at: &mut Option<Span>) -> bool {
    for s in stmts {
        if stmt_calls(cx, me, s, at) {
            return true;
        }

        // Anything that may return, or that splices in code (which may), ends the argument.
        if any_stmt(s, &mut |t| {
            matches!(
                t.kind,
                S::Return { .. } | S::Insert(_) | S::Using(_) | S::Break(_) | S::Continue(_)
            )
        }) {
            return false;
        }
    }

    false
}

/// Whether `s` reaches a call to `me` on every path through it.
fn stmt_calls(cx: &Cx, me: jaic::sema::ProcId, s: &Stmt, at: &mut Option<Span>) -> bool {
    match &s.kind {
        S::Expr(e) => calls(cx, me, e, at),
        S::Decl(d) => {
            d.kind == jaic::ast::DeclKind::Var
                && d.value
                    .get()
                    .into_iter()
                    .chain(d.extra_values())
                    .any(|e| calls(cx, me, e, at))
        }
        S::Assign {
            lhs,
            rhs,
            ..
        } => rhs.iter().chain(lhs).any(|e| calls(cx, me, e, at)),
        S::Return {
            values, ..
        } => values.iter().any(|a| calls(cx, me, &a.value, at)),
        S::Block(b) => always_calls(cx, me, &b.stmts, at),
        S::If {
            cond,
            then_branch,
            else_branch,
        } => {
            calls(cx, me, cond, at)
                || else_branch.as_deref().is_some_and(|other| {
                    always_calls(cx, me, std::slice::from_ref(then_branch), at)
                        && always_calls(cx, me, std::slice::from_ref(other), at)
                })
        }
        S::PushContext(push) => stmt_calls(cx, me, &push.body, at),
        S::StaticIf(branches) => {
            compiled_arm(cx, branches).is_some_and(|arm| always_calls(cx, me, arm, at))
        }
        S::Switch(sw) => calls(cx, me, &sw.value, at),
        S::While(w) => calls(cx, me, &w.cond, at),
        _ => false,
    }
}

/// Whether evaluating `e` always calls `me`: the calls under a short-circuit, an `ifx` branch or
/// a nested body may not run.
fn calls(cx: &Cx, me: jaic::sema::ProcId, e: &Expr, at: &mut Option<Span>) -> bool {
    let mut found = None;
    let mut stack = Vec::new();

    walk_node(Node::Expr(e), &mut stack, &mut |n, _| {
        let Node::Expr(x) = n else {
            return false;
        };

        if found.is_some() {
            return false;
        }

        match &x.kind {
            E::Binary(BinOp::And | BinOp::Or, left, _) => {
                if calls(cx, me, left, at) {
                    found = *at;
                }

                false
            }
            E::Ifx {
                cond, ..
            } => {
                if calls(cx, me, cond, at) {
                    found = *at;
                }

                false
            }
            E::Call {
                callee, ..
            } => {
                if is_me(cx, me, callee) {
                    found = Some(callee.span);
                    return false;
                }

                true
            }
            E::Proc(_)
            | E::Lambda {
                ..
            }
            | E::Run {
                ..
            }
            | E::Code(..)
            | E::Block(_)
            | E::Insert(_)
            | E::Asm(_)
            | E::ProcType(_)
            | E::Struct(_)
            | E::Enum(_) => false,
            _ => true,
        }
    });

    if found.is_some() {
        *at = found;
    }

    found.is_some()
}

/// Whether the call whose callee is `callee` reaches `me`.
fn is_me(cx: &Cx, me: jaic::sema::ProcId, callee: &Expr) -> bool {
    let procs = callee_procs(cx, callee);
    let span = match &callee.kind {
        E::Member(_, name, _) => name.span,
        _ => callee.span,
    };

    match procs.len() {
        0 => false,
        1 => procs[0] == me,
        _ => cx.compiler.ide_resolved_overload(span, &procs) == Some(me),
    }
}
