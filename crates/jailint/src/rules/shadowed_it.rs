//! `shadowed_it`: a `for` inside another hides the outer loop's `it` or `it_index`.
//!
//! ```jai
//! for rows {
//!     for cells_of(it) {
//!         total += it;       // the cell; the row is out of reach
//!     }
//!     print("%\n", it);      // the row
//! }
//! ```
//!
//! The same name means different things a few lines apart, and reaching for the row inside
//! the inner loop silently gets the cell. Name one of the iterators (`for row: rows`).
//!
//! Fires when an unnamed `for` nested in an unnamed loop's body uses its own `it`, and the
//! outer loop reads its `it` again after the inner loop. Copying the outer `it` to a name
//! before the inner loop (`row := it;`), the usual idiom, is not reported. Uses are told
//! apart by what the compiler resolved each `it` to.
//!
//! It also fires when a range loop that counts up from 0 in a named counter, nested in a loop
//! that has an `it_index`, reads `it_index`:
//!
//! ```jai
//! for row: rows {
//!     for column: 0..3 cells[it_index] = row;   // the column loop's index, not the row's
//! }
//! ```
//!
//! That index only repeats the counter, so the outer one was meant (`for row, y: rows`).
use jaic::ast::walk::{Node, walk, walk_node};
use jaic::ast::{For, ForOver, Stmt, StmtKind as S};
use jaic::intern::Sym;
use jaic::sema::EntityId;

use super::int_literal;
use crate::Finding;
use crate::syntax::Cx;

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo = super::RuleInfo {
    name: "shadowed_it",
    check,
    scope: super::Scope::Procedure,
};

pub(crate) fn check(cx: &Cx, out: &mut Vec<Finding>) {
    let it = Sym::intern("it");

    for p in cx.checked_procs() {
        if p.is_macro || !(p.clean || p.checked_until.is_some()) {
            continue;
        }

        walk(&p.body.stmts, &mut |n, _| {
            let Some(outer) = n.stmt() else {
                return true;
            };
            let S::For(f) = &outer.kind else {
                return true;
            };

            if !p.checked(outer.span) {
                return true;
            }

            hidden_index(cx, outer, f, out);

            if !binds_it(f, it) {
                return true;
            }

            let outer_vars = loop_vars(cx, outer, it);

            if outer_vars.is_empty() {
                return true;
            }

            // Inner loops binding `it` too (the first level of them).
            let mut stack = Vec::new();

            walk_node(Node::Stmt(&f.body), &mut stack, &mut |m, _| {
                let Some(inner) = m.stmt() else {
                    return true;
                };
                let S::For(g) = &inner.kind else {
                    return true;
                };

                if !binds_it(g, it) {
                    return true;
                }

                let inner_vars = loop_vars(cx, inner, it);

                // The outer `it` is read again after the inner loop: `it` changes meaning
                // and back. (Copying it to a name before the inner loop is the usual idiom.)
                if !inner_vars.is_empty()
                    && uses(cx, &g.body, &inner_vars)
                    && uses_after(cx, &f.body, &outer_vars, inner.span.end)
                {
                    let (line, _) = cx.lines.line_col(cx.text, outer.span.start as usize);

                    report(
                        out,
                        inner,
                        g,
                        format!(
                            "this loop's `it` hides the `it` of the loop on line {line}, which is also used"
                        ),
                        "name one of the iterators: `for name: ...`",
                    );
                }

                false
            });
            true
        });
    }
}

/// Range loops under `outer` that name their counter and still read `it_index`.
fn hidden_index(cx: &Cx, outer: &Stmt, f: &For, out: &mut Vec<Finding>) {
    if !implicit_index(f) {
        return;
    }

    let index = Sym::intern("it_index");
    let mut stack = Vec::new();

    walk_node(Node::Stmt(&f.body), &mut stack, &mut |m, _| {
        let Some(inner) = m.stmt() else {
            return true;
        };
        let S::For(g) = &inner.kind else {
            return true;
        };

        if !implicit_index(g) {
            return true;
        }

        if repeats_counter(g) && uses(cx, &g.body, &loop_vars(cx, inner, index)) {
            let (line, _) = cx.lines.line_col(cx.text, outer.span.start as usize);

            report(
                out,
                inner,
                g,
                format!(
                    "`it_index` in this loop is its own counter, not the index of the loop on line {line}"
                ),
                "name that loop's index: `for value, index: ...`",
            );
        }

        // A loop further in sees this one's `it_index`, and is checked against it.
        false
    });
}

/// The loop names its counter, and its `it_index` has the same value: it counts up from 0.
fn repeats_counter(f: &For) -> bool {
    let from_zero = matches!(&f.over, ForOver::Range(from, _) if int_literal(from) == Some(0));

    f.it.is_some() && from_zero && !f.reverse && f.reverse_if.is_none()
}

/// The loop's index is the implicit `it_index`.
fn implicit_index(f: &For) -> bool {
    !f.declares_in_caller() && f.iterator.is_none() && f.index.is_none()
}

/// A finding on the header of the loop `inner`.
fn report(out: &mut Vec<Finding>, inner: &Stmt, g: &For, message: String, help: &str) {
    let header_end = match &g.over {
        ForOver::Range(_, b) => b.span.end,
        ForOver::Collection(c) => c.span.end,
    };

    out.push(Finding {
        secondary: Vec::new(),
        start: inner.span.start as usize,
        end: header_end as usize,
        message,
        label: None,
        help: Some(help.into()),
        fix: None,
        strict: false,
    });
}

fn binds_it(f: &For, it: Sym) -> bool {
    !f.declares_in_caller() && f.iterator.is_none() && f.it.is_none_or(|i| i.name == it)
}

fn loop_vars(cx: &Cx, stmt: &Stmt, it: Sym) -> Vec<EntityId> {
    cx.locals(stmt.span)
        .iter()
        .copied()
        .filter(|&e| cx.compiler.entity(e).name == it)
        .collect()
}

/// Some identifier under `body` resolved to one of `vars`.
fn uses(cx: &Cx, body: &Stmt, vars: &[EntityId]) -> bool {
    uses_after(cx, body, vars, 0)
}

/// Some identifier under `body` starting at or after `from` resolved to one of `vars`.
fn uses_after(cx: &Cx, body: &Stmt, vars: &[EntityId], from: u32) -> bool {
    let mut found = false;
    let mut stack = Vec::new();

    walk_node(Node::Stmt(body), &mut stack, &mut |n, _| {
        if let Some(e) = n.expr()
            && matches!(e.kind, jaic::ast::ExprKind::Ident(_, _))
            && e.span.start >= from
            && cx.entities(e.span).iter().any(|x| vars.contains(x))
        {
            found = true;
        }

        !found
    });
    found
}
