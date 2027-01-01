//! Rule queries use checked body summaries, including selected polymorphic instances.
use jaic::ast::{Arg, Expr, ExprKind, UnOp};
use jaic::sema::ProcId;
use jaic::sema::scope::EntityKind;
use jaic::types::{ArrayKind, TypeKind};

use super::{callee_procs, lifetime_summary};
use crate::syntax::Cx;

#[derive(Clone, Copy)]
pub(super) enum Effect {
    OwnedReturn,
    Output,
    NoWrite,
    Exit,
    PushContext,
    Minimum,
    Maximum,
    Cleanup,
    CleanupFirst,
    ReleasedFirst,
}

impl Effect {
    fn matches(self, cx: &Cx, proc: ProcId, summary: &lifetime_summary::Summary) -> bool {
        match self {
            Self::OwnedReturn => summary.returns.get(&0).is_some_and(|(path, guard)| {
                guard.is_none()
                    && matches!(
                        path.root,
                        lifetime_summary::Root::Heap | lifetime_summary::Root::CallerAllocator
                    )
            }),
            Self::Output => summary.observable.output,
            Self::NoWrite => summary.writes_no_memory,
            Self::Exit => summary.observable.exit,
            Self::PushContext => summary.pushes_context,
            Self::Minimum => summary.ordering == Some(lifetime_summary::Ordering::Minimum),
            Self::Maximum => summary.ordering == Some(lifetime_summary::Ordering::Maximum),
            Self::Cleanup | Self::CleanupFirst | Self::ReleasedFirst => {
                // What the call frees below an argument on every path is released too.
                summary
                    .released_contents_all()
                    .iter()
                    .any(|(n, _)| matches!(self, Self::Cleanup) || *n == 0)
                    || summary.may.keys().any(|e| {
                        let lifetime_summary::Root::Parameter(n) = e.target.root else {
                            return false;
                        };

                        if e.kind != lifetime_summary::Kind::Free
                            || !matches!(self, Self::Cleanup) && n != 0
                        {
                            return false;
                        }

                        if e.target.steps.is_empty() {
                            return true;
                        }

                        if !lifetime_summary::descriptor_storage(&e.target.steps) {
                            return false;
                        }

                        let Some(ty) = cx.compiler.pr.procs[proc.0 as usize]
                            .sig
                            .as_ref()
                            .and_then(|s| s.params.get(n))
                            .map(|p| p.ty)
                        else {
                            return false;
                        };
                        let descriptor = |ty| {
                            matches!(
                                cx.compiler.ty.types.kind(ty),
                                jaic::types::TypeKind::String
                                    | jaic::types::TypeKind::Array {
                                        kind: jaic::types::ArrayKind::View
                                            | jaic::types::ArrayKind::Resizable,
                                        ..
                                    }
                            )
                        };

                        descriptor(ty)
                            || !matches!(self, Self::ReleasedFirst)
                                && cx.compiler.ty.types.pointee(ty).is_some_and(descriptor)
                    })
            }
        }
    }
}

pub(super) fn calls(cx: &Cx, callee: &Expr, effect: Effect) -> bool {
    every_target(cx, callee, |proc, summary| {
        effect.matches(cx, proc, summary)
    })
}

/// The call returns memory it owns: the callee allocates with the context allocator, or with an
/// allocator parameter that this call leaves at its default, and does not keep it where the
/// caller's caller still reaches it (see [`handed_on`]).
pub(super) fn owned_return(cx: &Cx, callee: &Expr, args: &[Arg]) -> bool {
    every_target(cx, callee, |proc, summary| {
        if handed_on(cx, proc, summary, args) {
            return false;
        }

        if Effect::OwnedReturn.matches(cx, proc, summary) {
            return true;
        }

        let Some((path, None)) = summary.returns.get(&0) else {
            return false;
        };
        let (lifetime_summary::Root::AllocatorParameter(n)
        | lifetime_summary::Root::AllocatorDefault(n)) = path.root
        else {
            return false;
        };
        let procedure = &cx.compiler.pr.procs[proc.0 as usize];
        let Some(param) = procedure.sig.as_ref().and_then(|s| s.params.get(n)) else {
            return false;
        };
        let Some(name) = param.name else {
            return false;
        };
        let position = procedure
            .lit
            .header
            .params
            .iter()
            .position(|q| q.name.is_some_and(|q| q.name == name));
        let positional = args
            .iter()
            .filter(|a| a.name.is_none() && !a.context && a.target.is_none())
            .count();

        param.default.is_some()
            && position.is_some_and(|p| positional <= p)
            && !args.iter().any(|a| a.name.is_some_and(|a| a.name == name))
    })
}

/// The callee keeps its result in a global, or in storage reached through an argument that
/// is not this call's own stack storage (`array_add(*ui.overlays, overlay)` for a `ui` the
/// caller was given): the result belongs to that storage, not to the caller. Storage that
/// dies with the calling frame (`*local`, `*local.field`) hands nothing on.
fn handed_on(cx: &Cx, proc: ProcId, summary: &lifetime_summary::Summary, args: &[Arg]) -> bool {
    summary.kept_returns.iter().any(|&(result, holder)| {
        result == 0
            && holder.is_none_or(|formal| {
                argument(cx, proc, formal, args).is_none_or(|a| !frame_storage(cx, a))
            })
    })
}

/// The argument this call passes for formal `formal`, unless it is left at its default.
fn argument<'a>(cx: &Cx, proc: ProcId, formal: usize, args: &'a [Arg]) -> Option<&'a Expr> {
    let procedure = &cx.compiler.pr.procs[proc.0 as usize];
    let name = procedure.sig.as_ref()?.params.get(formal)?.name?;

    if let Some(named) = args.iter().find(|a| a.name.is_some_and(|a| a.name == name)) {
        return Some(&named.value);
    }

    let position = procedure
        .lit
        .header
        .params
        .iter()
        .position(|q| q.name.is_some_and(|q| q.name == name))?;

    args.iter()
        .filter(|a| a.name.is_none() && !a.context && a.target.is_none())
        .nth(position)
        .filter(|a| !a.spread)
        .map(|a| &a.value)
}

/// `*x`, `*x.field` or `*x[0]` for a variable `x` of the calling procedure, with no pointer on
/// the way: the address of storage that dies with the call's frame.
fn frame_storage(cx: &Cx, e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Unary(UnOp::Star, inner) if frame_place(cx, inner))
}

/// `x`, `x.field` or `x[0]` for such a variable.
pub(super) fn frame_place(cx: &Cx, e: &Expr) -> bool {
    let types = &cx.compiler.ty.types;

    match &e.kind {
        ExprKind::Ident(..) => match &*cx.entities(e.span) {
            [only] => matches!(cx.compiler.entity(*only).kind, EntityKind::Local { .. }),
            _ => false,
        },
        ExprKind::Member(base, ..) => {
            cx.ty(base).is_some_and(|t| !types.is_pointer(t)) && frame_place(cx, base)
        }
        ExprKind::Index(base, _) => {
            cx.ty(base).is_some_and(|t| {
                matches!(
                    types.kind(types.repr(t)),
                    TypeKind::Array {
                        kind: ArrayKind::Fixed(_),
                        ..
                    }
                )
            }) && frame_place(cx, base)
        }
        _ => false,
    }
}

/// The call leaves what the caller can reach as it was: every target writes no memory, or is
/// the standard library's (which names none of the program's globals) and is handed no
/// pointer or procedure to reach it by.
pub(super) fn leaves_the_caller(cx: &Cx, callee: &Expr, args: &[Arg]) -> bool {
    if calls(cx, callee, Effect::NoWrite) {
        return true;
    }

    let procs = callee_procs(cx, callee);
    let Some(stdlib) = cx.compiler.options.stdlib_root() else {
        return false;
    };
    let fs = &cx.compiler.src.fs;
    let stdlib = fs.canonical(stdlib);
    let standard = |proc: &ProcId| {
        let lit = &cx.compiler.pr.procs[proc.0 as usize].lit;
        let path = &cx.compiler.src.sources.get(lit.header.span.file).path;

        !lit.header.flags.expand()
            && path
                .as_file()
                .is_some_and(|p| fs.canonical(p).starts_with(&stdlib))
    };
    let types = &cx.compiler.ty.types;

    !procs.is_empty()
        && procs.iter().all(standard)
        && args.iter().all(|a| {
            frame_storage(cx, &a.value)
                || cx.ty(&a.value).is_some_and(|t| {
                    // A view or a resizable array reaches elements it does not own.
                    !types.is_pointer(t)
                        && !matches!(
                            types.kind(t),
                            TypeKind::Proc(_)
                                | TypeKind::Array {
                                    kind: ArrayKind::View | ArrayKind::Resizable,
                                    ..
                                }
                        )
                })
        })
}

fn every_target(
    cx: &Cx,
    callee: &Expr,
    matches: impl Fn(ProcId, &lifetime_summary::Summary) -> bool,
) -> bool {
    let procs = callee_procs(cx, callee);
    let span = match &callee.kind {
        ExprKind::Member(_, name, _) => name.span,
        _ => callee.span,
    };
    let summaries = cx.run.summaries(cx.compiler);
    let matches = |proc: ProcId| {
        if let Some(summary) = summaries.procs.get(&proc) {
            return matches(proc, summary);
        }

        let mut instances = cx.compiler.pr.procs[proc.0 as usize]
            .instances
            .values()
            .filter_map(|id| summaries.procs.get(id).map(|s| (*id, s)))
            .peekable();
        instances.peek().is_some() && instances.all(|(id, summary)| matches(id, summary))
    };

    if let Some(chosen) = cx.compiler.ide_resolved_overload(span, &procs) {
        return matches(chosen);
    }

    !procs.is_empty() && procs.iter().all(|&proc| matches(proc))
}
