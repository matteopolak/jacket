//! `identical_branches`: `if c { A } else { A }`, `ifx c then a else a`.
//!
//! When both branches do the same thing the condition decides nothing. Either one branch was
//! meant to differ (a copied block not edited afterwards), or the `if` can go.
//!
//! Fires when the two branches of an `if`/`else` or an `ifx` are the same text, ignoring
//! whitespace and comments, and are not empty. Only a lone `if`/`else` is compared: the last
//! link of an `else if` chain (`else if f == .LAST { A } else { A }`) usually names its case
//! before the default on purpose. `#if` is left alone: its branches are often the same code
//! written for two platforms.
use jaic::ast::walk::Node;
use jaic::ast::{ExprKind as E, Stmt, StmtKind as S};

use super::{finding, pure, suggesting};
use crate::syntax::{Cx, is_atom};
use crate::walk::{At, Kind, Rule, Written};
use crate::{Edit, Finding};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo<super::Check> = super::RuleInfo {
    name: "identical_branches",
    check: super::Check::nodes::<IdenticalBranches>(),
    scope: super::Scope::Procedure,
};

#[derive(Default)]
struct IdenticalBranches;

impl Rule for IdenticalBranches {
    type Code = Written;

    const ON: &'static [Kind] = &[Kind::If, Kind::Ifx];

    fn node<'a>(&mut self, at: &At<'_, 'a>, node: Node<'a>, out: &mut Vec<Finding>) {
        let cx = at.cx;

        match node {
            Node::Stmt(s) => {
                if let S::If {
                    cond,
                    then_branch,
                    else_branch: Some(other),
                    ..
                } = &s.kind
                    && !matches!(other.kind, S::If { .. })
                    && !empty(then_branch)
                    && !chain_tail(s, at.up)
                    && same(cx, &**then_branch, &**other)
                {
                    let message = "both branches of this `if` are the same".to_string();
                    let help = "the condition decides nothing: was one branch meant to differ?"
                        .to_string();

                    // Without the test and the second copy, the block that is left runs
                    // as it did; only an `if` whose condition has no effect can lose it.
                    out.push(if pure(cond) && matches!(then_branch.kind, S::Block(_)) {
                        suggesting(
                            s.span,
                            message,
                            help,
                            "keep one copy and drop the condition",
                            vec![Edit {
                                start: s.span.start as usize,
                                end: s.span.end as usize,
                                text: cx.whole_src(&**then_branch).trim().to_string(),
                            }],
                        )
                    } else {
                        finding(s.span, message, Some(help))
                    });
                }
            }
            Node::Expr(e) => {
                if let E::Ifx {
                    cond,
                    then_value: Some(a),
                    else_value: Some(b),
                    is_static: false,
                    ..
                } = &e.kind
                    && same(cx, a, b)
                {
                    let message = "both branches of this `ifx` are the same".to_string();
                    let help = "the condition decides nothing: was one branch meant to differ?"
                        .to_string();

                    out.push(if pure(cond) {
                        suggesting(
                            e.span,
                            message,
                            help,
                            "keep one copy and drop the condition",
                            vec![Edit {
                                start: e.span.start as usize,
                                end: e.span.end as usize,
                                text: if is_atom(a) {
                                    cx.whole_src(a).trim().to_string()
                                } else {
                                    format!("({})", cx.whole_src(a).trim())
                                },
                            }],
                        )
                    } else {
                        finding(e.span, message, Some(help))
                    });
                }
            }
        }
    }
}

/// `s` is the `else if` that ends a longer chain. `... else if x == LAST { A } else { A }`
/// spells out the last case before the default on purpose, so it is left alone.
fn chain_tail(s: &Stmt, up: &[Node]) -> bool {
    matches!(up.last(), Some(Node::Stmt(parent))
        if matches!(&parent.kind, S::If { else_branch: Some(e), .. } if std::ptr::eq(&raw const **e, s)))
}

fn empty(s: &Stmt) -> bool {
    match &s.kind {
        S::Block(b) => b.stmts.iter().all(|s| matches!(s.kind, S::Empty)),
        S::Empty => true,
        _ => false,
    }
}

/// The tokens of `a` and `b` (comments and layout are not tokens) are the same.
/// Both are written with the same tokens, the parentheses around them included.
fn same<'n>(cx: &Cx, a: impl Into<Node<'n>>, b: impl Into<Node<'n>>) -> bool {
    let span = |node: Node<'_>| {
        let (start, end) = cx.whole(node);

        jaic::source::Span::new(cx.file, start, end)
    };

    cx.same_token_ranges(span(a.into()), span(b.into()))
}
