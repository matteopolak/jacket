//! `self_assignment`: `x = x;`, `p.pos = p.pos;`.
//!
//! Assigning a value to itself does nothing. It is almost always a slip: a local copied to a
//! field of the same name after `using info;` (where both sides now name the field), or one
//! side of a copy pasted wrong.
//!
//! Fires on a plain `=` with one target whose two sides are the same side-effect-free
//! expression (names, member paths, indexing; no calls), spelled the same. Macros and
//! polymorphic bodies are checked too: the statement does nothing in every instance. The
//! editor offers to remove the statement; `--fix` does not, since the slip may be the other
//! side. A statement alone on its line is removed with the line and its ending; with a comment
//! or other code beside it, only the statement goes.
//!
//! The two sides must also resolve to the same entities, name by name. Under `using info;`
//! a target `mode` is `info.mode` while a value `mode` may be a local declared before the
//! `using`; a name found only through `using` that is also declared earlier in the procedure
//! is ambiguous and not reported.
use jaic::ast::walk::{Node, walk_node};
use jaic::ast::{AssignOp, Expr, ExprKind, StmtKind as S};
use jaic::intern::Sym;
use jaic::lexer::{P, Tok};
use jaic::sema::EntityId;

use super::{finding, same_pure, statement_lines};
use crate::syntax::Cx;
use crate::walk::{At, Kind, Rule, Written};
use crate::{Edit, Finding, Fix};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo<super::Check> = super::RuleInfo {
    name: "self_assignment",
    check: super::Check::nodes::<SelfAssignment>(),
    scope: super::Scope::Procedure,
};

#[derive(Default)]
struct SelfAssignment;

impl Rule for SelfAssignment {
    type Code = Written;

    const ON: &'static [Kind] = &[Kind::Assign];

    fn node<'a>(&mut self, at: &At<'_, 'a>, node: Node<'a>, out: &mut Vec<Finding>) {
        let cx = at.cx;

        let Some(procedure) = at.procedure else {
            return;
        };
        let Some(s) = node.stmt() else {
            return;
        };

        if let S::Assign {
            op: AssignOp::Assign,
            lhs,
            rhs,
        } = &s.kind
            && let ([l], [r]) = (lhs.as_slice(), rhs.as_slice())
            && same_pure(cx, l, r)
            && same_place(cx, procedure.header.span.start, s.span.start, l, r)
        {
            let target = cx.whole_src(l).trim();
            let mut found = finding(
                s.span,
                format!("`{target}` is assigned to itself"),
                Some("this does nothing; was another value or target meant? (after `using`, both sides name the same field)".into()),
            );
            let (start, end) = statement_lines(cx, s.span);

            found.fix = Some(Fix {
                title: "remove the statement".into(),
                edits: vec![Edit {
                    start,
                    end,
                    text: String::new(),
                }],
                machine_applicable: false,
            });
            out.push(found);
        }
    }
}

/// Both sides denote the same place. Spelling is not enough: after `using info;` the target
/// `mode` can be the field `info.mode` while the value `mode` is a local declared outside the
/// `using` scope. Names are compared by what the compiler resolved them to; a name it did not
/// resolve to an entity (one found through `using`) that is also declared as a local or
/// parameter earlier in the procedure is ambiguous, so it is left alone.
pub(super) fn same_place(cx: &Cx, from: u32, to: u32, l: &Expr, r: &Expr) -> bool {
    let (a, b) = (resolved(cx, l), resolved(cx, r));

    a == b
        && a.iter()
            .all(|(name, ents)| !ents.is_empty() || !declared_before(cx, *name, from, to))
}

fn resolved(cx: &Cx, e: &Expr) -> Vec<(Sym, Vec<EntityId>)> {
    let mut out = Vec::new();
    let mut stack = Vec::new();

    walk_node(Node::Expr(e), &mut stack, &mut |n, _| {
        if let Some(x) = n.expr()
            && let ExprKind::Ident(name, _) = x.kind
        {
            out.push((name, cx.entities(x.span).to_vec()));
        }

        true
    });
    out
}

/// `name :`, `name :=` or `name ::` is written in `from..to`.
fn declared_before(cx: &Cx, name: Sym, from: u32, to: u32) -> bool {
    cx.name_tokens(name, from, to).any(|i| {
        matches!(
            cx.tokens.get(i + 1).map(|t| &t.tok),
            Some(Tok::Punct(P::Colon | P::ColonEq | P::ColonColon))
        )
    })
}
