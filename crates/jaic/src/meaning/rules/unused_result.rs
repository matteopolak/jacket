//! `unused_result`: `trim(line);`, `to_upper_copy(name);`, `min(a, b);` as statements.
//!
//! These procedures only compute a value: they do not change their arguments. Calling
//! one as a statement does nothing (or leaks the copy it made), and the usual intent was to
//! update the argument: `line = trim(line);`.
//!
//! Fires on an expression statement that calls a procedure declared with the note
//! `@UseResult` (the library marks its value-returning `String`, `Basic` and `Math`
//! procedures; a program marks its own the same way), when the call returns a value and no
//! argument is a pointer (`normalize(*v)` normalizes in place). A procedure that is also noted
//! `@Locks` is reported whatever its arguments: its result says whether the lock was taken.
use crate::ast::walk::{Node, walk};
use crate::ast::{Expr, ExprKind as E, StmtKind as S};
use crate::intern::Sym;
use crate::lints::{Edit, Fix};
use crate::meaning::{Finding, Site, State};
use crate::source::Span;

pub fn check(site: &Site, _: &State, out: &mut Vec<Finding>) {
    if site.generated() {
        return;
    }

    for p in &site.procs {
        if !(p.clean || p.checked_until.is_some()) {
            continue;
        }

        walk(&p.body.stmts, &mut |n, chain| {
            let Some(s) = n.stmt() else {
                return false;
            };
            let S::Expr(e) = &s.kind else {
                return true;
            };

            if !p.checked(s.span) {
                return true;
            }

            let E::Call {
                callee,
                args,
                ..
            } = &e.kind
            else {
                return true;
            };

            if chain.iter().any(|a| matches!(a, Node::Expr(_))) {
                return true;
            }

            let Some(call) = site.discard(e, callee, args) else {
                return true;
            };

            if !call.returns || (call.by_pointer && !call.locks) {
                return true;
            }

            let name = site.whole_src(&**callee).trim();
            let text = site.whole_src(e).trim();

            if call.locks {
                out.push(finding(
                    e.span,
                    format!(
                        "the result of `{name}` is discarded; the lock may not have been taken"
                    ),
                    "check the result before going on".into(),
                    Vec::new(),
                ));

                return true;
            }

            let mut edits = Vec::new();
            let help = match args.first() {
                Some(first)
                    if pure(&first.value)
                        && root_ident(&first.value).is_some()
                        && first.name.is_none()
                        && call.same_type =>
                {
                    let target = site.whole_src(&first.value).trim();

                    edits.push(Edit {
                        start: e.span.start as usize,
                        end: e.span.start as usize,
                        text: format!("{target} = "),
                    });
                    format!("to update the argument, write `{target} = {text};`")
                }
                _ => "keep the result in a variable, or remove the call".into(),
            };
            let message =
                format!("the result of `{name}` is discarded; it does not change its arguments");

            out.push(finding(e.span, message, help, edits));
            true
        });
    }
}

fn finding(span: Span, message: String, help: String, edits: Vec<Edit>) -> Finding {
    Finding {
        start: span.start as usize,
        end: span.end as usize,
        message,
        label: None,
        alternatives: Vec::new(),
        fix: (!edits.is_empty()).then(|| Fix {
            title: "assign the result back to the argument".into(),
            edits,
            machine_applicable: false,
        }),
        help: Some(help),
    }
}

fn root_ident(e: &Expr) -> Option<(Sym, Span)> {
    match &e.kind {
        E::Ident(n, _) => Some((*n, e.span)),
        E::Member(base, ..) | E::Index(base, _) => root_ident(base),
        E::Unary(crate::ast::UnOp::Deref, base) => root_ident(base),
        _ => None,
    }
}

/// Evaluating `e` has no effect beyond its value.
fn pure(e: &Expr) -> bool {
    match &e.kind {
        E::Ident(..)
        | E::Int(..)
        | E::Float(..)
        | E::Bool(_)
        | E::Null
        | E::Str(_)
        | E::Char(_)
        | E::InferredMember(_) => true,
        E::Member(base, ..) => pure(base),
        E::Index(a, b) | E::Binary(_, a, b) => pure(a) && pure(b),
        E::Unary(_, a) => pure(a),
        E::Cast {
            value, ..
        } => pure(value),
        _ => false,
    }
}
