//! `uninit_read`: `total: int = ---; for xs total += it;`.
//!
//! `= ---` leaves a variable's memory as it was: whatever the stack held before. Reading it
//! before writing it gives a different value from run to run.
//!
//! Fires on a local declared `name: T = ---;` whose first mention in the statements after it,
//! in the same block, reads it: as a value (`print("%", x)`, `return x;`), through a field or
//! element (`x.a`, `x[0]`), or as the target of an operator assignment (`x += 1;`). Anything
//! else as the first mention ends the check: an assignment to it or a part of it, taking its
//! address (`init(*x)`, `for *x`), a `.data` or `.count` of a fixed-size array, a compiler
//! built-in such as `type_of(x)`, or code the scan cannot follow (`#insert`, `#asm`, a macro).
//! Procedures that use `using` are skipped.
use jaic::ast::walk::{Node, walk_node};
use jaic::ast::{AssignOp, DeclKind, Expr, ExprKind as E, Stmt, StmtKind as S};
use jaic::sema::EntityId;
use jaic::types::{ArrayKind, TypeKind};

use super::frees::{local_of, opaque};
use super::{PlaceUse, finding, place_use, suggesting};
use crate::syntax::{Cx, ProcSite};
use crate::walk::{At, Kind, Rule, Whole};
use crate::{Edit, Finding};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo<super::Check> = super::RuleInfo {
    name: "uninit_read",
    check: super::Check::nodes::<UninitRead>(),
    scope: super::Scope::Procedure,
};

#[derive(Default)]
struct UninitRead {
    /// The procedure being walked uses `using`, so it is skipped.
    has_using: bool,
}

impl Rule for UninitRead {
    type Code = Whole;

    const ON: &'static [Kind] = &[Kind::Procedure, Kind::List];

    fn procedure<'a>(&mut self, _cx: &Cx<'a>, p: &ProcSite<'a>, _out: &mut Vec<Finding>) {
        self.has_using = p.header.params.iter().any(|q| q.using)
            || p.body
                .stmts
                .iter()
                .any(|s| super::any_stmt(s, &mut |s| matches!(s.kind, S::Using(_))));
    }

    fn list<'a>(&mut self, at: &At<'_, 'a>, list: &'a [Stmt], out: &mut Vec<Finding>) {
        let cx = at.cx;

        if self.has_using {
            return;
        }

        for (k, s) in list.iter().enumerate() {
            let Some((var, name)) = uninitialized(cx, s) else {
                continue;
            };

            if let Some(read) = first_read(cx, var, &list[k + 1..]) {
                let message = format!("`{name}` is read here before anything is written to it");
                let help = format!(
                    "`= ---` leaves `{name}` holding whatever was in memory: give it a \
                     value first, or drop the `= ---`"
                );
                // Without `= ---` the variable starts out zeroed.
                let init = match &s.kind {
                    S::Decl(d) => d.ty.as_ref().zip(d.value.get()),
                    _ => None,
                };

                out.push(match init {
                    Some((ty, value)) => suggesting(
                        read.span,
                        message,
                        help,
                        "drop the `= ---` so it starts out zeroed",
                        vec![Edit {
                            start: cx.whole(ty).1,
                            end: cx.whole(value).1,
                            text: String::new(),
                        }],
                    ),
                    None => finding(read.span, message, Some(help)),
                });
            }
        }
    }
}

/// `name: T = ---;`: the variable and its name.
fn uninitialized<'a>(cx: &'a Cx, s: &Stmt) -> Option<(EntityId, &'a str)> {
    let S::Decl(d) = &s.kind else {
        return None;
    };

    if d.kind != DeclKind::Var || d.names.len() != 1 || d.using || !d.notes.is_empty() {
        return None;
    }

    if !matches!(d.value.get()?.kind, E::Uninit) {
        return None;
    }

    let name = &d.names[0];
    let ents = cx.locals(name.span);
    let [var] = &*ents else {
        return None;
    };

    Some((*var, name.name.as_str()))
}

/// The first mention of `var` in `rest`, when it reads the variable.
fn first_read<'a>(cx: &Cx, var: EntityId, rest: &'a [Stmt]) -> Option<&'a Expr> {
    // A deferred read runs after the statements that follow it.
    let mut deferred = None;

    for s in rest {
        if opaque(cx, s) {
            return None;
        }

        let mut decided: Option<Option<&Expr>> = None;
        let mut stack = Vec::new();

        walk_node(Node::Stmt(s), &mut stack, &mut |n, chain| {
            if decided.is_some() {
                return false;
            }

            let Node::Expr(e) = n else {
                return true;
            };

            if !matches!(e.kind, E::Ident(_, _)) || local_of(cx, e) != Some(var) {
                return true;
            }

            decided = Some(match place_use(e, chain) {
                PlaceUse::Address => None,
                PlaceUse::Write if operator_assigned(e, chain) => Some(e),
                PlaceUse::Write => None,
                PlaceUse::Read if not_a_read(cx, e, chain) => None,
                PlaceUse::Read => Some(e),
            });
            false
        });

        match decided {
            Some(found) if matches!(s.kind, S::Defer { .. }) => deferred = deferred.or(found),
            Some(found) => return found,
            None => {}
        }
    }

    deferred
}

/// `x += 1;` with `x` itself as the target: it reads `x` first.
fn operator_assigned(e: &Expr, chain: &[Node<'_>]) -> bool {
    matches!(chain.last(), Some(Node::Stmt(s)) if matches!(&s.kind,
        S::Assign { op: AssignOp::Op(_), lhs, .. } if lhs.iter().any(|l| l.span == e.span)))
}

/// A mention that does not read the contents: `.data`/`.count` of a fixed-size array, or an
/// argument of a compiler built-in (`type_of(x)`, `size_of(type_of(x))`).
fn not_a_read(cx: &Cx, e: &Expr, chain: &[Node<'_>]) -> bool {
    if let Some(Node::Expr(p)) = chain.last()
        && let E::Member(base, member, _) = &p.kind
        && base.span == e.span
        && matches!(member.name.as_str(), "data" | "count")
        && fixed_array(cx, e)
    {
        return true;
    }

    super::in_builtin(cx, chain)
}

fn fixed_array(cx: &Cx, e: &Expr) -> bool {
    let Some(ty) = cx.ty(e) else {
        return false;
    };
    let types = &cx.compiler.ty.types;

    matches!(
        types.kind(types.repr_struct(ty)),
        TypeKind::Array {
            kind: ArrayKind::Fixed(_),
            ..
        }
    )
}
