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

use super::paths::{Enter, Follow, follow};
use super::{callee_procs, effects, finding, statement_range, suggesting};
use crate::syntax::Cx;
use crate::walk::{At, Kind, Rule, Whole};
use crate::{Edit, Finding};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo<super::Check> = super::RuleInfo {
    name: "leaked_allocation",
    check: super::Check::nodes::<LeakedAllocation>(),
    scope: super::Scope::Procedure,
};

#[derive(Default)]
struct LeakedAllocation {
    allocator: ChangesAllocator,
}

impl Rule for LeakedAllocation {
    type Code = Whole;

    const ON: &'static [Kind] = &[Kind::Decl];

    fn node<'a>(&mut self, at: &At<'_, 'a>, node: Node<'a>, out: &mut Vec<Finding>) {
        let cx = at.cx;
        let (Some(p), Some(stmt)) = (at.procedure, node.stmt()) else {
            return;
        };
        let S::Decl(d) = &stmt.kind else {
            return;
        };
        let Some(call) = allocation(cx, d) else {
            return;
        };

        if !self.allocator.in_procedure(at) {
            check_local(cx, p.body, d, call, at.following(stmt), out);
        }
    }
}

/// Reports what happens to the memory the local of `d` holds, which `call` allocated; `rest`
/// is what follows the declaration in its block.
fn check_local<'a>(
    cx: &Cx<'a>,
    body: &'a Block,
    d: &'a Decl,
    call: &'a Expr,
    rest: &'a [Stmt],
    out: &mut Vec<Finding>,
) {
    let name = d.names[0];
    let Some(var) = (if let [only] = &*cx.locals(name.span) {
        Some(*only)
    } else {
        None
    }) else {
        return;
    };
    let Some(uses) = uses(cx, body, d, var) else {
        return;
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
    } else if let Some(exit) = early_exit(cx, d, call, &uses, rest) {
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

/// [`changes_allocator`] of the procedure last asked about, so that it is worked out only
/// for procedures that have something to report, and once.
#[derive(Default)]
pub(super) struct ChangesAllocator {
    /// Where the procedure's body starts, and the answer.
    last: Option<(u32, bool)>,
}

impl ChangesAllocator {
    /// The answer for the procedure `at` is in; `true` outside any.
    pub(super) fn in_procedure(&mut self, at: &At<'_, '_>) -> bool {
        let Some(p) = at.procedure else {
            return true;
        };
        let start = p.body.span.start;

        match self.last {
            Some((last, answer)) if last == start => answer,
            _ => {
                let answer = changes_allocator(at.cx, p.header, &p.body.stmts);

                self.last = Some((start, answer));
                answer
            }
        }
    }
}

/// The procedure may run under another allocator, or does something the scan cannot follow.
fn changes_allocator(cx: &Cx, header: &ProcHeader, body: &[Stmt]) -> bool {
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
        E::Member(base, ..) | E::Index(base, _) | E::Unary(UnOp::Deref, base) => {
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

        if matches!(e.kind, E::Ident(sym, _) if sym == name) && e.span.start >= after {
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
    decl: &Decl,
    call: &Expr,
    uses: &Uses,
    rest: &'a [Stmt],
) -> Option<&'a Stmt> {
    let mut paths = Paths {
        uses,
        name: decl.names[0].name,
        reported: rest.first().and_then(|next| failure_check(cx, next, call)),
        exit: None,
    };

    follow(
        cx,
        &mut paths,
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

/// The paths through the statements after the declaration.
struct Paths<'a, 'u> {
    uses: &'u Uses,
    /// The allocated local.
    name: Sym,
    /// The condition of an `if` that asks the call's own argument how the call went.
    reported: Option<Span>,
    exit: Option<&'a Stmt>,
}

impl<'a> Follow<'a> for Paths<'a, '_> {
    type State = State;

    fn step(&mut self, s: &'a Stmt, mut state: State) -> State {
        state.handled |= self.handles(s.span);
        state
    }

    fn exit(&mut self, s: &'a Stmt, state: State) -> Option<State> {
        if !state.handled && !state.tested && !self.handles(s.span) && self.exit.is_none() {
            self.exit = Some(s);
        }

        None
    }

    fn enter(&mut self, s: &'a Stmt, mut state: State) -> Option<Enter<State>> {
        let condition = match &s.kind {
            S::If {
                cond, ..
            } => {
                state.handled |= self.handles(cond.span);
                Some(cond.span)
            }
            S::While(w) => Some(w.cond.span),
            S::Switch(switch) => Some(switch.value.span),
            S::For(f) => {
                state.handled |= match &f.over {
                    ForOver::Collection(over) => self.handles(over.span),
                    ForOver::Range(a, b) => self.handles(a.span) || self.handles(b.span),
                };
                None
            }
            // An `#if` branch may not be compiled, and `push_context` changes the allocator.
            _ => return None,
        };
        let tested = condition.is_some_and(|c| self.mentions(c) || self.reported == Some(c));

        Some(Enter {
            before: state,
            inside: State {
                tested: state.tested || tested,
                ..state
            },
        })
    }

    fn join(
        &mut self,
        cond: &'a Expr,
        before: State,
        then: Option<State>,
        other: Option<State>,
    ) -> Option<State> {
        if then.is_none() && other.is_none() {
            return None;
        }

        // Whoever holds something left in the branch, so the rest runs without it.
        let empty = then.is_none() && holds(cond, self.name);

        Some(State {
            handled: then.is_some_and(|a| a.handled) || other.is_some_and(|b| b.handled),
            tested: before.tested || empty,
        })
    }
}

impl Paths<'_, '_> {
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
    let E::Member(state, ..) = &flag.kind else {
        return None;
    };
    let E::Ident(state, _) = state.kind else {
        return None;
    };
    let given = |value: &Expr| match &value.kind {
        E::Unary(UnOp::Star, inner) => matches!(inner.kind, E::Ident(sym, _) if sym == state),
        E::Ident(sym, _) => {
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
    let is_name = |e: &Expr| matches!(e.kind, E::Ident(sym, _) if sym == name);
    let is_count = |e: &Expr| matches!(&e.kind, E::Member(base, field, _) if is_name(base) && field.name.as_str() == "count");
    let is_zero = |e: &Expr| matches!(e.kind, E::Int(n, ..) if n.get() == 0);

    match &cond.kind {
        E::Binary(BinOp::Gt | BinOp::Ne, a, b) if is_count(a) && is_zero(b) => true,
        E::Binary(BinOp::Lt | BinOp::Ne, a, b) if is_zero(a) && is_count(b) => true,
        E::Member(base, field, _) => {
            is_name(base) && matches!(field.name.as_str(), "count" | "data")
        }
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
            E::Member(base, ..) | E::Index(base, _) if base.span == cur.span => cur = p,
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
