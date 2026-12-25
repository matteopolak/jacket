//! `leaked_allocation`: `buffer := alloc(1024);` in a procedure that never frees it, returns it
//! or hands it on.
//!
//! A checked procedure body can return newly allocated storage that the caller owns. If the
//! caller keeps it in a local and does nothing that could pass ownership on or release it,
//! the memory is leaked.
//!
//! ```jai
//! scratch := New(Parser);          // never freed, returned or passed on
//! scratch.depth = 0;
//! if scratch.depth > 3 return;
//! ```
//!
//! Fires on a declaration of one local (`x := f(...)`, `x: T = cast(*T) f(...)`) whose value is
//! a call with an inferred owned result, when every later mention of `x` in the procedure is
//! harmless: reading or writing a number, bool or enum member through it (`x.count`,
//! `x.value = 1`, `x[i] = 0`), comparing it, testing it in an `if` or `while`, or standing alone
//! as a statement. Any other mention counts as handling the memory and silences the rule:
//! passing `x` (or anything reached through it) to a call, freeing calls and `defer`red
//! ones included; returning it; assigning it or a pointer into it elsewhere; taking its
//! address; putting it in a literal; reassigning `x`. Procedure-wide, it stays quiet when the
//! procedure uses `push_context`, assigns `context`, calls a macro (`push_allocator` is one),
//! has `#insert`, `#asm` or `using`, when the allocating call carries a `,,` context change, or
//! when the name is also mentioned where the rule cannot follow it (a nested procedure, a code
//! block): the allocator in force may be temporary storage, and then nothing is leaked.
//!
//! A call whose procedure also keeps the result somewhere that outlives the call, in a global
//! or in storage reached through an argument (`array_add(*owner.items, item); return item;`),
//! hands the memory to that storage and returns only a borrowed pointer, unless the argument
//! is the address of the caller's own variable (`open(*local)`), which dies with it.
//!
//! When something later does handle `x`, a `return`, or a `break` or `continue` out of the block
//! that declares it, is still a leak if no statement on the way there handled it. A branch that
//! may have handled it counts as handled, and an exit under a condition that mentions `x`
//! (`if !x return;`) is quiet, since `x` may hold nothing there. So is one after `if x { .. }`
//! that always leaves, and so is one in the statement after `x := read(*r);` under `r.bad`,
//! which asks `r` how the call went (`r` passed by address or as a pointer). There is no fix: freeing `x` early and again later would
//! free it twice.
//!
//! Off by default: ownership conventions differ, and a program that allocates once for its whole
//! run may leak on purpose.
use jaic::ast::walk::{Node, walk};
use jaic::ast::{
    BinOp, Block, Decl, Expr, ExprKind as E, ForOver, ProcHeader, Stmt, StmtKind as S, UnOp,
};
use jaic::intern::Sym;
use jaic::sema::EntityId;
use jaic::source::Span;
use jaic::types::TypeKind;

use super::{callee_procs, effects, finding, statement_lists, statement_range, suggesting};
use crate::syntax::Cx;
use crate::{Edit, Finding};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo = super::RuleInfo {
    name: "leaked_allocation",
    check,
    scope: super::Scope::Procedure,
};

pub(crate) fn check(cx: &Cx, out: &mut Vec<Finding>) {
    for p in cx.checked_procs() {
        if !p.clean || p.is_macro || changes_allocator(cx, p.header, &p.body.stmts) {
            continue;
        }

        let mut decls: Vec<(&Decl, &Expr)> = Vec::new();

        walk(&p.body.stmts, &mut |n, _| {
            if let Some(Stmt {
                kind: S::Decl(d), ..
            }) = n.stmt()
                && let Some(call) = allocation(cx, d)
            {
                decls.push((d, call));
            }

            true
        });

        for (d, call) in decls {
            let name = d.names[0];
            let Some(var) = (if let [only] = &*cx.locals(name.span) {
                Some(*only)
            } else {
                None
            }) else {
                continue;
            };

            let Some(uses) = uses(cx, p.body, d, var) else {
                continue;
            };

            if uses.handling.is_empty() {
                let callee = match &call.kind {
                    E::Call {
                        callee, ..
                    } => cx.whole_src(callee).trim(),
                    _ => "",
                };
                let message = format!(
                    "`{}` holds memory from `{callee}` that is never freed, returned or handed on",
                    name.name.as_str()
                );
                let help = format!(
                    "free it when done, for example `defer free({});` right after this line",
                    name.name.as_str()
                );
                let pointer = d
                    .value
                    .get()
                    .and_then(|v| cx.ty(v))
                    .is_some_and(|t| cx.compiler.ty.types.is_pointer(t));

                out.push(if pointer {
                    let end = statement_range(cx, d.span).1;
                    let (_, indent) = cx.line_start(d.span.start as usize);

                    suggesting(
                        name.span,
                        message,
                        help,
                        "free it when the procedure ends",
                        vec![Edit {
                            start: end,
                            end,
                            text: format!("\n{indent}defer free({});", name.name.as_str()),
                        }],
                    )
                } else {
                    finding(name.span, message, Some(help))
                });
            } else if let Some(exit) = early_exit(cx, p.body, d, call, &uses) {
                let name_text = name.name.as_str();
                let mut leak = finding(
                    exit.span,
                    format!(
                        "this `{}` leaks the memory `{name_text}` holds",
                        match exit.kind {
                            S::Break(_) => "break",
                            S::Continue(_) => "continue",
                            _ => "return",
                        }
                    ),
                    Some(format!(
                        "free `{name_text}` before leaving, or `defer free({name_text});` after \
                         the allocation in place of the later release"
                    )),
                );

                leak.secondary.push((name.span, "allocated here".into()));
                out.push(leak);
            }
        }
    }
}

/// The declaration names one local and initialises it from an owned result, possibly cast.
fn allocation<'a>(cx: &Cx, d: &'a Decl) -> Option<&'a Expr> {
    if d.names.len() != 1 || d.rare.is_some() || d.using || d.backtick {
        return None;
    }

    let mut value = d.value.get()?;

    while let E::Cast {
        value: inner, ..
    } = &value.kind
    {
        value = inner;
    }

    let E::Call {
        callee,
        args,
        ..
    } = &value.kind
    else {
        return None;
    };

    (effects::owned_return(cx, callee, args) && !args.iter().any(|a| a.context)).then_some(value)
}

/// The procedure may run under another allocator, or does something the scan cannot follow.
pub(super) fn changes_allocator(cx: &Cx, header: &ProcHeader, body: &[Stmt]) -> bool {
    if header.params.iter().any(|q| q.using) {
        return true;
    }

    let mut found = false;

    walk(body, &mut |n, _| {
        match n {
            Node::Stmt(s) => match &s.kind {
                S::PushContext(_) | S::PushContextDefer(_) | S::Using(_) | S::Insert(_) => {
                    found = true;
                }
                S::Assign {
                    lhs, ..
                } => {
                    found |= lhs.iter().any(mentions_context);
                }
                _ => {}
            },
            Node::Expr(e) => match &e.kind {
                E::Insert(_) | E::Asm(_) | E::Backtick(_) => found = true,
                E::Call {
                    callee, ..
                } => {
                    found |= callee_procs(cx, callee)
                        .iter()
                        .any(|&p| cx.compiler.pr.procs[p.0 as usize].lit.header.flags.expand());
                }
                _ => {}
            },
        }

        !found
    });
    found
}

/// The access path starts at `context`.
fn mentions_context(e: &Expr) -> bool {
    match &e.kind {
        E::Context => true,
        E::Member(base, _) | E::Index(base, _) | E::Unary(UnOp::Deref, base) => {
            mentions_context(base)
        }
        _ => false,
    }
}

/// Where the allocated local is mentioned after its declaration.
struct Uses {
    all: Vec<Span>,
    /// The mentions that free it or may let it escape.
    handling: Vec<Span>,
}

/// The mentions of `var`, or `None` when one is hidden from the scan.
fn uses(cx: &Cx, body: &Block, decl: &Decl, var: EntityId) -> Option<Uses> {
    let name = decl.names[0].name;
    let after = decl.span.end;
    let mut uses = Uses {
        all: Vec::new(),
        handling: Vec::new(),
    };
    let mut seen = 0usize;

    walk(&body.stmts, &mut |n, chain| {
        let Node::Expr(e) = n else {
            return true;
        };

        if matches!(e.kind, E::Ident(sym) if sym == name) && e.span.start >= after {
            seen += 1;

            if cx.entities(e.span).contains(&var) {
                uses.all.push(e.span);

                if !harmless(cx, e, chain) {
                    uses.handling.push(e.span);
                }
            }
        }

        true
    });
    // A mention the walk did not reach (a nested procedure, a code block) may free or keep it.
    let written = cx
        .name_tokens(name, after, body.span.end.max(after))
        .count();

    (written == seen).then_some(uses)
}

/// The first statement that leaves the block declaring the local while no statement on the
/// way there has handled it.
fn early_exit<'a>(
    cx: &Cx,
    body: &'a Block,
    decl: &Decl,
    call: &Expr,
    uses: &Uses,
) -> Option<&'a Stmt> {
    let mut rest: &[Stmt] = &[];

    statement_lists(&body.stmts, &mut |list| {
        if let Some(at) = list
            .iter()
            .position(|s| matches!(s.kind, S::Decl(_)) && s.span == decl.span)
        {
            rest = &list[at + 1..];
        }
    });

    let mut paths = Paths {
        uses,
        name: decl.names[0].name,
        reported: rest.first().and_then(|next| failure_check(cx, next, call)),
        loops: Vec::new(),
        exit: None,
    };

    paths.list(
        rest,
        State {
            handled: false,
            tested: false,
        },
    );
    paths.exit
}

/// What the statements so far did on a path.
#[derive(Clone, Copy)]
struct State {
    /// The memory was freed or handed on, or may have been.
    handled: bool,
    /// The path is under a condition that mentions the local.
    tested: bool,
}

/// A walk of the paths through the statements after the declaration.
struct Paths<'a, 'u> {
    uses: &'u Uses,
    /// The allocated local.
    name: Sym,
    /// The condition of an `if` that asks the call's own argument how the call went.
    reported: Option<Span>,
    /// The names of the loops entered since the declaration.
    loops: Vec<Sym>,
    exit: Option<&'a Stmt>,
}

impl<'a> Paths<'a, '_> {
    /// The state where `stmts` falls through, or `None` when every path leaves.
    fn list(&mut self, stmts: &'a [Stmt], mut state: State) -> Option<State> {
        for s in stmts {
            state = self.statement(s, state)?;
        }

        Some(state)
    }

    fn statement(&mut self, s: &'a Stmt, mut state: State) -> Option<State> {
        match &s.kind {
            S::Return {
                ..
            } => {
                self.leave(s, state);
                None
            }
            S::Break(label) | S::Continue(label) => {
                let leaves = label.map_or(self.loops.is_empty(), |l| !self.loops.contains(&l.name));

                if leaves {
                    self.leave(s, state);
                }

                None
            }
            S::Block(b) => self.list(&b.stmts, state),
            S::If {
                cond,
                then_branch,
                else_branch,
            } => {
                state.handled |= self.handles(cond.span);
                let inner = State {
                    tested: state.tested
                        || self.mentions(cond.span)
                        || self.reported == Some(cond.span),
                    ..state
                };
                let then = self.statement(then_branch, inner);
                let other = match else_branch {
                    Some(e) => self.statement(e, inner),
                    None => Some(inner),
                };
                let handled = match (then, other) {
                    (None, None) => return None,
                    (a, b) => a.is_some_and(|a| a.handled) || b.is_some_and(|b| b.handled),
                };

                // Whoever holds something left in the branch, so the rest runs without it.
                let empty = then.is_none() && holds(cond, self.name);

                Some(State {
                    handled,
                    tested: state.tested || empty,
                })
            }
            S::While(w) => {
                let tested = state.tested || self.mentions(w.cond.span);
                let label = w.label.map(|l| l.name);

                self.looped(
                    label,
                    &w.body,
                    State {
                        tested,
                        ..state
                    },
                );
                state.handled |= self.handles(s.span);
                Some(state)
            }
            S::For(f) => {
                let label = f.it.map_or_else(|| Sym::intern("it"), |i| i.name);

                state.handled |= match &f.over {
                    ForOver::Collection(over) => self.handles(over.span),
                    ForOver::Range(a, b) => self.handles(a.span) || self.handles(b.span),
                };
                self.looped(Some(label), &f.body, state);
                state.handled |= self.handles(s.span);
                Some(state)
            }
            S::Switch(switch) => {
                let tested = state.tested || self.mentions(switch.value.span);

                for case in &switch.cases {
                    self.list(
                        &case.body,
                        State {
                            tested,
                            ..state
                        },
                    );
                }

                state.handled |= self.handles(s.span);
                Some(state)
            }
            _ => {
                state.handled |= self.handles(s.span);
                Some(state)
            }
        }
    }

    fn looped(&mut self, label: Option<Sym>, body: &'a Stmt, state: State) {
        // An unnamed `while` still keeps a bare `break` inside it.
        self.loops.push(label.unwrap_or_else(|| Sym::intern("")));
        self.statement(body, state);
        self.loops.pop();
    }

    fn leave(&mut self, s: &'a Stmt, state: State) {
        if !state.handled && !state.tested && !self.handles(s.span) && self.exit.is_none() {
            self.exit = Some(s);
        }
    }

    fn mentions(&self, span: Span) -> bool {
        self.uses.all.iter().any(|&u| within(span, u))
    }

    fn handles(&self, span: Span) -> bool {
        self.uses.handling.iter().any(|&u| within(span, u))
    }
}

/// The condition of `next` when it reads a member of a value `call` could write to, as in
/// `x := read(r); if r.bad return;`: the call may have failed and returned nothing.
fn failure_check(cx: &Cx, next: &Stmt, call: &Expr) -> Option<Span> {
    let S::If {
        cond, ..
    } = &next.kind
    else {
        return None;
    };
    let E::Call {
        args, ..
    } = &call.kind
    else {
        return None;
    };
    let flag = match &cond.kind {
        E::Unary(UnOp::Not, inner) => inner,
        _ => cond,
    };
    let E::Member(state, _) = &flag.kind else {
        return None;
    };
    let E::Ident(state) = state.kind else {
        return None;
    };
    let given = |value: &Expr| match &value.kind {
        E::Unary(UnOp::Star, inner) => matches!(inner.kind, E::Ident(sym) if sym == state),
        E::Ident(sym) => {
            *sym == state
                && cx
                    .ty(value)
                    .is_some_and(|t| cx.compiler.ty.types.is_pointer(t))
        }
        _ => false,
    };

    args.iter().any(|a| given(&a.value)).then_some(cond.span)
}

/// `x`, `x.count`, `x.data`, `x.count > 0` or `x != null`: true only when `x` holds something,
/// and false only when it holds nothing.
fn holds(cond: &Expr, name: Sym) -> bool {
    let is_name = |e: &Expr| matches!(e.kind, E::Ident(sym) if sym == name);
    let is_count = |e: &Expr| matches!(&e.kind, E::Member(base, field) if is_name(base) && field.name.as_str() == "count");
    let is_zero = |e: &Expr| matches!(e.kind, E::Int(n, ..) if n.get() == 0);

    match &cond.kind {
        E::Binary(BinOp::Gt | BinOp::Ne, a, b) if is_count(a) && is_zero(b) => true,
        E::Binary(BinOp::Lt | BinOp::Ne, a, b) if is_zero(a) && is_count(b) => true,
        E::Member(base, field) => is_name(base) && matches!(field.name.as_str(), "count" | "data"),
        E::Binary(BinOp::Ne, a, b) => is_name(a) && matches!(b.kind, E::Null),
        _ => is_name(cond),
    }
}

fn within(outer: Span, inner: Span) -> bool {
    outer.file == inner.file && outer.start <= inner.start && inner.end <= outer.end
}

/// A mention of the allocated local that neither frees it nor lets it escape.
fn harmless(cx: &Cx, e: &Expr, chain: &[Node<'_>]) -> bool {
    let mut cur = e;
    let mut i = chain.len();

    while i > 0 {
        let Node::Expr(p) = chain[i - 1] else {
            break;
        };

        match &p.kind {
            E::Member(base, _) | E::Index(base, _) if base.span == cur.span => cur = p,
            E::Unary(UnOp::Deref, inner) if inner.span == cur.span => cur = p,
            _ => break,
        }

        i -= 1;
    }

    let projected = cur.span != e.span;
    let parent = i.checked_sub(1).map(|k| chain[k]);

    match parent {
        Some(Node::Stmt(s)) => match &s.kind {
            S::Assign {
                lhs, ..
            } if lhs.iter().any(|l| l.span == cur.span) => projected,
            S::Expr(x) if x.span == cur.span => true,
            S::If {
                cond, ..
            } if cond.span == cur.span => true,
            S::While(w) if w.cond.span == cur.span => true,
            _ => projected && scalar(cx, cur),
        },
        Some(Node::Expr(p)) => match &p.kind {
            E::Binary(
                BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge,
                ..,
            ) => true,
            E::Unary(UnOp::Star, _) => false,
            _ => projected && scalar(cx, cur),
        },
        None => false,
    }
}

/// The expression is a number, bool or enum: copying it keeps nothing alive.
fn scalar(cx: &Cx, e: &Expr) -> bool {
    let types = &cx.compiler.ty.types;

    cx.ty(e).is_some_and(|t| {
        matches!(
            types.kind(types.repr(t)),
            TypeKind::Int { .. } | TypeKind::Float { .. } | TypeKind::Bool
        )
    })
}
