//! `manual_index_counter`: a counter kept next to a `for` loop that always equals `it_index`.
//!
//! ```jai
//! n := 0;
//! for names {
//!     print("% %\n", n, it);
//!     n += 1;
//! }
//! ```
//!
//! The loop already counts: `it_index` is the position of `it`. A hand-kept counter is one more
//! thing to get wrong (a `continue` that skips the increment, a second increment).
//!
//! Fires when, in one block, `n := 0` (an `s64` starting at zero) comes before a forward
//! `for` over an array or string, nothing mentions `n` in between or after the loop, and the loop body
//! ends with `n += 1` (with no `continue` that could skip it) or starts with `defer n += 1;`.
//! Every other mention of `n` in the body must read it.
use jaic::ast::walk::{Node, walk_node};
use jaic::ast::{AssignOp, BinOp, Decl, DeclKind, ExprKind as E, ForOver, Stmt, StmtKind as S};
use jaic::intern::Sym;
use jaic::types::{TypeId, TypeKind};

use super::{PlaceUse, place_use};
use crate::syntax::{Cx, ProcSite};
use crate::walk::{At, Checked, Kind, Rule};
use crate::{Edit, Finding, Fix};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo<super::Check> = super::RuleInfo {
    name: "manual_index_counter",
    check: super::Check::nodes::<ManualIndexCounter>(),
    scope: super::Scope::Procedure,
};

#[derive(Default)]
struct ManualIndexCounter;

impl Rule for ManualIndexCounter {
    type Code = Checked;

    const ON: &'static [Kind] = &[Kind::Procedure, Kind::Stmt];

    fn procedure<'a>(&mut self, cx: &Cx<'a>, p: &ProcSite<'a>, out: &mut Vec<Finding>) {
        examine_block(cx, p, &p.body.stmts, p.body.span.end, out);
    }

    fn node<'a>(&mut self, at: &At<'_, 'a>, node: Node<'a>, out: &mut Vec<Finding>) {
        let cx = at.cx;
        let Some(p) = at.procedure else {
            return;
        };

        if let Some(s) = node.stmt() {
            match &s.kind {
                S::Block(b) => examine_block(cx, p, &b.stmts, b.span.end, out),
                // A `case` body and the arms of a `#if` are statement lists of their own.
                S::Switch(sw) | S::StaticSwitch(sw) => {
                    for c in &sw.cases {
                        examine_block(cx, p, &c.body, c.span.end, out);
                    }
                }
                S::StaticIf(si) => {
                    examine_block(cx, p, &si.then_branch, si.then_arm.end, out);

                    if let Some(arm) = si.else_arm {
                        examine_block(cx, p, &si.else_branch, arm.end, out);
                    }
                }
                _ => {}
            }
        }
    }
}

/// `n := 0;`: the counter's name.
fn counter(cx: &Cx, d: &Decl) -> Option<Sym> {
    if d.kind != DeclKind::Var || d.names.len() != 1 || d.backtick || d.using {
        return None;
    }

    let name = d.names[0];

    match d.value.get() {
        Some(v) if matches!(v.kind, E::Int(n, ..) if n.get() == 0) => {}
        _ => return None,
    }

    // An `s64`, as `it_index` is.
    let ents = cx.locals(name.span);
    let all_s64 = ents.iter().all(|&e| {
        matches!(cx.compiler.entity(e).kind, jaic::sema::scope::EntityKind::Local { ty, .. } if ty == TypeId::S64)
    });

    (all_s64 && !ents.is_empty()).then_some(name.name)
}

/// `n += 1`.
fn is_increment(s: &Stmt, n: Sym) -> bool {
    matches!(&s.kind, S::Assign { op: AssignOp::Op(BinOp::Add), lhs, rhs }
        if lhs.len() == 1 && rhs.len() == 1
            && matches!(lhs[0].kind, E::Ident(x, _) if x == n)
            && matches!(rhs[0].kind, E::Int(n, ..) if n.get() == 1))
}

fn examine_block(cx: &Cx, p: &ProcSite, stmts: &[Stmt], block_end: u32, out: &mut Vec<Finding>) {
    for (k, s) in stmts.iter().enumerate() {
        let S::For(f) = &s.kind else {
            continue;
        };

        if !p.checked(s.span) {
            continue;
        }

        if f.reverse || f.reverse_if.is_some() || f.iterator.is_some() || f.declares_in_caller() {
            continue;
        }

        let ForOver::Collection(c) = &f.over else {
            continue;
        };

        if !cx.ty(c).is_some_and(|t| {
            matches!(
                cx.compiler.ty.types.kind(t),
                TypeKind::Array { .. } | TypeKind::String
            )
        }) {
            continue;
        }

        let S::Block(body) = &f.body.kind else {
            continue;
        };
        // The counter, declared earlier in this block.
        let Some((decl_stmt, name)) = stmts[..k].iter().rev().find_map(|d| match &d.kind {
            S::Decl(decl) => counter(cx, decl).map(|n| (d, n)),
            _ => None,
        }) else {
            continue;
        };
        let decl_name_span = match &decl_stmt.kind {
            S::Decl(d) => d.names[0].span,
            _ => continue,
        };

        // Inserted code can name the counter without it being written here.
        if cx.has_insert(s.span.start, s.span.end) {
            continue;
        }

        // Nothing between the declaration and the loop's body, nor after the loop, mentions
        // the counter.
        if cx.mentions(name, decl_stmt.span.end, f.body.span.start, decl_name_span)
            || cx.mentions(name, s.span.end, block_end, decl_name_span)
        {
            continue;
        }

        let first = body.stmts.first();
        let last = body.stmts.last();
        let (increment, deferred) = match (first, last) {
            (
                Some(Stmt {
                    kind:
                        S::Defer {
                            body: d,
                            backtick: false,
                            scope: None,
                        },
                    span,
                    ..
                }),
                _,
            ) if is_increment(d, name) => (*span, true),
            (_, Some(l)) if is_increment(l, name) => (l.span, false),
            _ => continue,
        };
        let index_name = f.index.map_or("it_index", |i| i.name.as_str());
        let mut uses = Vec::new();
        let mut ok = true;
        let mut rebinding: Vec<jaic::source::Span> = Vec::new();
        let mut stack = Vec::new();
        let counter_entities = cx.locals(decl_name_span);
        let is_counter = |at| cx.entities(at).iter().any(|x| counter_entities.contains(x));

        // `n += 1` of an `n` declared in the body counts something else.
        if let Some(st) = body.stmts.iter().find(|st| st.span == increment)
            && let S::Assign {
                lhs, ..
            } = match &st.kind {
                S::Defer {
                    body, ..
                } => &body.kind,
                kind => kind,
            }
            && !is_counter(lhs[0].span)
        {
            continue;
        }

        walk_node(Node::Stmt(&f.body), &mut stack, &mut |n, chain| {
            if !ok {
                return false;
            }

            match n {
                Node::Stmt(st) => {
                    if st.span == increment {
                        return false;
                    }

                    match &st.kind {
                        S::Remove(_) => ok = false,
                        // A `continue` of this loop skips an increment at the end.
                        S::Continue(label) if !deferred => {
                            // The walk starts at the body: any loop above is a nested one.
                            let nested = chain.iter().any(|a| {
                                matches!(
                                    a,
                                    Node::Stmt(Stmt {
                                        kind: S::For(_) | S::While(_),
                                        ..
                                    })
                                )
                            });

                            if !nested || label.is_some() {
                                ok = false;
                            }
                        }
                        S::For(inner)
                            if inner.it.map_or("it", |i| i.name.as_str()) == index_name
                                || inner.index.map_or("it_index", |i| i.name.as_str())
                                    == index_name =>
                        {
                            rebinding.push(st.span);
                        }
                        // The index's name may mean something else from here on.
                        S::Using(_) => ok = false,
                        S::Decl(d)
                            if d.using || d.names.iter().any(|n| n.name.as_str() == index_name) =>
                        {
                            ok = false;
                        }
                        _ => {}
                    }

                    true
                }
                Node::Expr(e) => {
                    if let E::Ident(x, _) = e.kind
                        && x == name
                    {
                        let inside = rebinding
                            .iter()
                            .any(|r| r.start <= e.span.start && e.span.end <= r.end);

                        // A `defer` runs after the increment the counter's value counts.
                        let deferred = chain.iter().any(|a| {
                            matches!(
                                a,
                                Node::Stmt(Stmt {
                                    kind: S::Defer { .. },
                                    ..
                                })
                            )
                        });

                        if cx.entities(e.span).is_empty() {
                            // Not checked: cannot tell which `n` this is.
                            ok = false;
                        } else if !is_counter(e.span) {
                            // A variable of the same name declared in the body.
                        } else if inside || deferred || place_use(e, chain) != PlaceUse::Read {
                            ok = false;
                        } else {
                            uses.push(e.span);
                        }
                    }

                    true
                }
            }
        });

        if !ok {
            continue;
        }

        let mut edits = Vec::new();
        let (a, b) = cx.statement_removal(decl_stmt.span);

        edits.push(Edit {
            start: a,
            end: b,
            text: String::new(),
        });
        let (a, b) = cx.statement_removal(increment);

        edits.push(Edit {
            start: a,
            end: b,
            text: String::new(),
        });

        for u in &uses {
            edits.push(Edit {
                start: u.start as usize,
                end: u.end as usize,
                text: index_name.into(),
            });
        }

        let help = format!("use `{index_name}` instead of counting by hand");

        out.push(Finding {
            secondary: Vec::new(),
            start: decl_name_span.start as usize,
            end: decl_name_span.end as usize,
            message: format!("`{name}` always equals `{index_name}` of the loop that follows"),
            label: None,
            help: Some(help.clone()),
            fix: Some(Fix {
                title: help,
                edits,
                machine_applicable: true,
            }),
            strict: false,
        });
    }
}
