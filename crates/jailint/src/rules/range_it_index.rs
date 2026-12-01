//! `range_it_index`: `it_index` in a loop over a range (`for 0..9 print("%", it_index);`).
//!
//! A range loop binds `it_index`, counting from 0, as every `for` does. Other Jai compilers bind no
//! index there and reject a second loop name (`for v, i: 0..9`). There, `it_index` in the body is
//! an enclosing loop's index, or unknown, so the same code means something else. For code that
//! must build the same way everywhere, write the count from the value (`it - start`), or name the
//! enclosing loop's index when that is the one meant (`for name, i: names`).
//!
//! Fires on `it_index` in the body of a range loop that does not name its index, unless a loop
//! between them binds its own, and on the index name of `for v, i: a..b`. Off by default
//! (`compatibility`). No fix: which index was meant is the author's call.
use jaic::ast::walk::{Node, walk, walk_node};
use jaic::ast::{ExprKind as E, ForOver, StmtKind as S};
use jaic::intern::Sym;

use crate::Finding;
use crate::syntax::Cx;

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo = super::RuleInfo {
    name: "range_it_index",
    category: crate::config::Category::Compatibility,
    summary: "`it_index` or a named index in a loop over a range (`for 0..9 print(\"%\", it_index);`)",
    check,
    scope: super::Scope::Procedure,
};

pub(crate) fn check(cx: &Cx, out: &mut Vec<Finding>) {
    let it_index = Sym::intern("it_index");

    for p in cx.checked_procs() {
        walk(&p.body.stmts, &mut |n, _| {
            let Some(s) = n.stmt() else {
                return true;
            };
            let S::For(f) = &s.kind else {
                return true;
            };

            if !matches!(f.over, ForOver::Range(..)) {
                return true;
            }

            if let Some(index) = f.index {
                out.push(super::finding(
                    index.span,
                    format!(
                        "a loop over a range names its index `{}`; other Jai compilers allow one name here",
                        index.name.as_str()
                    ),
                    Some("count from the value instead: `it - start`".into()),
                ));

                return true;
            }

            // `for it_index: 0..n` names the value `it_index`.
            if f.it.is_some_and(|i| i.name == it_index) {
                return true;
            }

            let mut stack = Vec::new();

            walk_node(Node::Stmt(&f.body), &mut stack, &mut |n, _| {
                // A loop that does not name its index binds its own `it_index`.
                if let Some(inner) = n.stmt()
                    && let S::For(inner) = &inner.kind
                {
                    return inner.index.is_some();
                }

                if let Some(e) = n.expr()
                    && matches!(e.kind, E::Ident(name) if name == it_index)
                {
                    out.push(super::finding(
                        e.span,
                        "`it_index` in a loop over a range: other Jai compilers bind no index here, so they read an enclosing loop's `it_index`, or none".into(),
                        Some(
                            "write the count from the value (`it - start`), or name the enclosing loop's index if that is the one meant"
                                .into(),
                        ),
                    ));
                }

                true
            });

            true
        });
    }
}
