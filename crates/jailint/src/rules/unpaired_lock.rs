//! `unpaired_lock`: `lock(*mutex);` and a `return` that leaves it locked.
//!
//! A lock that one path forgets to release blocks every other thread that wants it.
//!
//! ```jai
//! lock(*state.mutex);
//! if state.closed return false;      // still locked
//! state.count += 1;
//! unlock(*state.mutex);
//! ```
//!
//! Procedures declare what they do to a lock with notes: `@Locks` on a procedure that takes
//! the lock its first argument names, `@Unlocks` on the one that gives it back. Fires on a
//! statement-level call of a `@Locks` procedure at the top level of a procedure body when some
//! path from it reaches a `return`, or the end of the body, without a call of an `@Unlocks`
//! procedure on the same first argument (compared as written, ignoring whitespace) or a
//! `defer` of one. A `defer` earlier in the body counts too.
//!
//! Only paths made of statements in sequence, `if`/`else` and blocks are followed. Anything
//! else stays quiet: a loop or `switch` that mentions the unlock or returns without it (a loop
//! holding a `return` and no unlock is reported at that `return`), `break` and `continue`, a
//! branch that unlocks while its sibling does not, `#insert`, `using` and macro calls. A
//! procedure that is itself `@Locks` is a wrapper and is not checked, and so is a lock taken
//! inside a nested block.
use jaic::ast::{Expr, ExprKind as E, Stmt, StmtKind as S};
use jaic::source::Span;

use super::frees::opaque;
use super::paths::{Enter, Follow, follow};
use super::{calls_noted, finding, has_note, statement_range, suggesting};
use crate::syntax::{Cx, ProcSite};
use crate::walk::{Kind, Rule, Whole};
use crate::{Edit, Finding};

/// What a path knows of a lock taken before it. Only a lock still held can change: once the
/// scan has seen it given back, or cannot tell, it says nothing more.
#[derive(Clone, Copy, PartialEq)]
enum Held {
    Locked,
    Unlocked,
    Unsure,
}

/// The paths from a call that locks `arg`.
struct Lock<'w, 'c, 'a> {
    cx: &'w Cx<'c>,
    arg: &'a Expr,
    /// The first `return` that leaves it held.
    leak: Option<Span>,
}

impl<'a> Follow<'a> for Lock<'_, '_, 'a> {
    type State = Held;

    fn step(&mut self, s: &'a Stmt, held: Held) -> Held {
        if held != Held::Locked {
            return held;
        }

        match &s.kind {
            S::Expr(e) if unlocks(self.cx, e, self.arg) => Held::Unlocked,
            S::Defer {
                body, ..
            } if releases(self.cx, body, self.arg) => Held::Unlocked,
            S::Defer {
                ..
            } => held,
            _ if opaque(self.cx, s) => Held::Unsure,
            _ => held,
        }
    }

    fn exit(&mut self, s: &'a Stmt, held: Held) -> Option<Held> {
        if held != Held::Locked || !matches!(s.kind, S::Return { .. }) {
            return None;
        }

        // A `return` the scan cannot read may unlock on its way out.
        if opaque(self.cx, s) {
            return Some(Held::Unsure);
        }

        self.leak.get_or_insert(s.span);
        None
    }

    fn enter(&mut self, s: &'a Stmt, held: Held) -> Option<Enter<Held>> {
        if matches!(s.kind, S::If { .. }) {
            return Some(Enter::same(held));
        }

        // A loop, `switch` or `#if` is followed only while the lock is held and nothing in it
        // unlocks or does anything unseen.
        if held != Held::Locked {
            return None;
        }

        let unsure = opaque(self.cx, s)
            || releases(self.cx, s, self.arg)
            || defers_release(self.cx, s, self.arg);

        Some(Enter::same(if unsure {
            Held::Unsure
        } else {
            held
        }))
    }

    fn join(
        &mut self,
        _: &'a Expr,
        _: Held,
        then: Option<Held>,
        other: Option<Held>,
    ) -> Option<Held> {
        match (then, other) {
            (Some(a), Some(b)) if a != b => Some(Held::Unsure),
            (a, b) => a.or(b),
        }
    }

    fn after(&mut self, _: &'a Stmt, before: Held) -> Held {
        before
    }
}

/// Some `defer` inside `s` releases `arg`.
fn defers_release(cx: &Cx, s: &Stmt, arg: &Expr) -> bool {
    super::any_stmt(
        s,
        &mut |t| matches!(&t.kind, S::Defer { body, .. } if releases(cx, body, arg)),
    )
}

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo<super::Check> = super::RuleInfo {
    name: "unpaired_lock",
    check: super::Check::nodes::<UnpairedLock>(),
    scope: super::Scope::Procedure,
};

#[derive(Default)]
struct UnpairedLock;

impl Rule for UnpairedLock {
    type Code = Whole;

    const ON: &'static [Kind] = &[Kind::Procedure];

    fn procedure<'a>(&mut self, cx: &Cx<'a>, p: &ProcSite<'a>, out: &mut Vec<Finding>) {
        let wrapper = cx
            .procs_with_header(p.header.span)
            .iter()
            .any(|&id| has_note(cx, id, "Locks"));

        if wrapper {
            return;
        }

        let list = &p.body.stmts;

        for (k, s) in list.iter().enumerate() {
            let Some((arg, call)) = lock_call(cx, s) else {
                continue;
            };

            if list[..k]
                .iter()
                .any(|s| matches!(&s.kind, S::Defer { body, .. } if releases(cx, body, arg)))
            {
                continue;
            }

            let mut lock = Lock {
                cx,
                arg,
                leak: None,
            };
            let end = follow(cx, &mut lock, &list[k + 1..], Held::Locked);
            let shown = cx.whole_src(arg).trim();
            let (message, help, at) = match (lock.leak, end) {
                (Some(at), _) => (
                    format!("this `return` leaves `{shown}` locked"),
                    "unlock it before returning, or `defer` the unlock right after locking",
                    at,
                ),
                (None, Some(Held::Locked)) => (
                    format!(
                        "`{shown}` is locked here but the procedure can end without unlocking it"
                    ),
                    "unlock it on every path, or `defer` the unlock right after locking",
                    call,
                ),
                _ => continue,
            };
            // Deferring the unlock is offered when nothing below unlocks by hand (a second
            // unlock would then run twice) and the call is spelled `lock(...)`.
            let defer = (!list[k + 1..].iter().any(|t| releases(cx, t, arg)))
                .then(|| deferred_unlock(cx, s))
                .flatten();

            out.push(match defer {
                Some(text) => {
                    let end = statement_range(cx, s.span).1;
                    let (_, indent) = cx.line_start(s.span.start as usize);

                    suggesting(
                        at,
                        message,
                        help.into(),
                        "unlock when the procedure ends",
                        vec![Edit {
                            start: end,
                            end,
                            text: format!("\n{indent}{text}"),
                        }],
                    )
                }
                None => finding(at, message, Some(help.into())),
            });
        }
    }
}

/// `defer unlock(...);` for a statement `lock(...);`: the same arguments, with the callee's
/// last word `lock` turned into `unlock`. `None` for any other spelling.
fn deferred_unlock(cx: &Cx, s: &Stmt) -> Option<String> {
    let S::Expr(e) = &s.kind else {
        return None;
    };
    let E::Call {
        callee, ..
    } = &e.kind
    else {
        return None;
    };
    let name = cx.whole_src(callee).trim();
    let stem = name.strip_suffix("lock")?;

    if stem.ends_with("un") || stem.ends_with(|c: char| c.is_alphanumeric()) {
        return None;
    }

    let args = cx.text.get(cx.whole(callee).1..e.span.end as usize)?.trim();
    Some(format!("defer {stem}unlock{args};"))
}

/// The statement is only a call of a `@Locks` procedure with an argument: the first argument
/// and the call's span.
fn lock_call<'a>(cx: &Cx, s: &'a Stmt) -> Option<(&'a Expr, Span)> {
    let S::Expr(e) = &s.kind else {
        return None;
    };
    let E::Call {
        callee,
        args,
        ..
    } = &e.kind
    else {
        return None;
    };
    let first = args.first()?;

    (calls_noted(cx, callee, "Locks") && !first.spread).then_some((&first.value, e.span))
}

/// The expression is a call of an `@Unlocks` procedure on `arg`.
fn unlocks(cx: &Cx, e: &Expr, arg: &Expr) -> bool {
    let E::Call {
        callee,
        args,
        ..
    } = &e.kind
    else {
        return false;
    };

    calls_noted(cx, callee, "Unlocks")
        && args
            .first()
            .is_some_and(|a| !a.spread && cx.same_tokens(&a.value, arg))
}

/// Some statement in `s` (nested blocks included) unlocks `arg`.
fn releases(cx: &Cx, s: &Stmt, arg: &Expr) -> bool {
    super::any_stmt(
        s,
        &mut |t| matches!(&t.kind, S::Expr(e) if unlocks(cx, e, arg)),
    )
}
