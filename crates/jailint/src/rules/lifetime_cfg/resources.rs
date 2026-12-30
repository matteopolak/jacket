//! Released resources and escaping storage: the operations that end or let out storage, and
//! the findings about it.
use std::collections::VecDeque;

use jaic::fxhash::{HashMap, HashSet};
use jaic::ide::lifetimes::{
    LifetimeArgument, LifetimeBody, LifetimeEvent as Event, LifetimeOperand,
};
use jaic::ir::Val;
use jaic::sema::{ProcId, ScopeId};
use jaic::source::Span;
use jaic::types::{TypeId, TypeKind};

use super::{Cell, Cells, DEAD, End, LIVE, Model, Op, Release, Sweep, What, contains, inside};
use crate::rules::lifetime_places::Places;
use crate::rules::lifetime_summary::{Kind as EffectKind, Resolver, Root, Summaries};
use crate::{Finding, syntax::Cx};

mod boxed;
mod calls;
mod diagnostics;
mod retained;
mod retained_witness;
mod stores;
mod temporary;
mod witnesses;
use diagnostics::Proof;

use super::region::States;

#[derive(Clone, Copy, Debug)]
pub(super) enum Origin {
    /// A dynamic array's data pointer, at the release of the array's storage.
    Released,
    Heap,
    Temporary,
    Stack(ScopeId),
    Statement(Span),
    Incoming,
    Until(ProcId),
}

#[derive(Default)]
pub(crate) struct Reports {
    pub use_after_free: Vec<Finding>,
    pub double_free: Vec<Finding>,
    pub returned_local_address: Vec<Finding>,
    pub temp_storage_escape: Vec<Finding>,
}

pub(super) fn operand_cell(
    cx: &Cx,
    places: &mut Places,
    cells: &mut Cells,
    arg: &LifetimeArgument,
) -> Option<usize> {
    Some(match arg.operand {
        LifetimeOperand::Value(v) => value_cell(cx, places, cells, v, arg.ty),
        LifetimeOperand::Place(v) => cells.id(Cell::Place(places.place(v, arg.ty))),
        LifetimeOperand::Other => return None,
    })
}

pub(super) fn value_cell(
    cx: &Cx,
    places: &mut Places,
    cells: &mut Cells,
    value: Val,
    ty: TypeId,
) -> usize {
    if cx.compiler.ir_ty(ty).is_none() {
        cells.id(Cell::Place(places.place(value, ty)))
    } else {
        cells.id(Cell::Value(value))
    }
}

#[derive(Clone, Copy)]
struct Call<'a> {
    callee: &'a ProcId,
    event: &'a Event,
    args: &'a [LifetimeArgument],
    results: &'a [(usize, Val, TypeId)],
    span: &'a Span,
}

pub(super) struct Builder<'a> {
    cx: &'a Cx<'a>,
    summaries: &'a Summaries,
    locals: HashMap<Val, ScopeId>,
    boxed: HashMap<Val, ScopeId>,
    parameters: HashSet<Val>,
    stack: HashSet<Val>,
    returns: HashSet<Val>,
    released_values: HashSet<Val>,
    value_spans: HashMap<(Val, TypeId), Span>,
    store_spans: HashMap<Span, Span>,
    member_spans: HashMap<Span, Span>,
}

impl<'a> Builder<'a> {
    pub(super) fn new(
        cx: &'a Cx<'a>,
        body: &LifetimeBody,
        summaries: &'a Summaries,
        places: &Places,
    ) -> Self {
        let mut locals = HashMap::default();
        let mut parameters = HashSet::default();
        let mut returns = HashSet::default();
        let mut released_values = HashSet::default();
        let mut value_spans = HashMap::default();
        let mut store_spans = HashMap::default();
        let mut member_spans = HashMap::default();

        for e in body.blocks.iter().flat_map(|b| &b.events) {
            match e {
                Event::Local {
                    place,
                    scope,
                    ..
                } => {
                    locals.insert(*place, storage_scope(body, *scope));
                }
                Event::Parameter {
                    place, ..
                } => {
                    parameters.insert(*place);
                }
                Event::Expression {
                    operand: LifetimeOperand::Value(v),
                    ty,
                    span,
                    ..
                } => {
                    value_spans.entry((*v, *ty)).or_insert(*span);
                }
                Event::Return {
                    value,
                    ty,
                    ..
                } if cx.compiler.ir_ty(*ty).is_none() => {
                    returns.insert(*value);
                }
                Event::Call {
                    callee,
                    args,
                    ..
                } if crate::rules::lifetime_movement::released_formal(cx.compiler, *callee)
                    .is_some() =>
                {
                    if let Some(a) = args.iter().find(|a| {
                        Some(a.formal)
                            == crate::rules::lifetime_movement::released_formal(
                                cx.compiler,
                                *callee,
                            )
                    }) && let LifetimeOperand::Value(v) = a.operand
                    {
                        released_values.insert(v);
                    }
                }
                Event::IndirectCall {
                    callee,
                    args,
                    allocator: false,
                    ..
                } => {
                    let targets = summaries.targets.get(body.procedure, *callee);

                    for e in targets
                        .procedures
                        .iter()
                        .filter_map(|p| summaries.procs.get(p))
                        .flat_map(|s| s.may.keys())
                        .filter(|e| e.kind == EffectKind::Free && e.target.steps.is_empty())
                    {
                        if let Root::Parameter(formal) = e.target.root
                            && let Some(arg) = args.iter().find(|a| a.formal == formal)
                            && let LifetimeOperand::Value(v) = arg.operand
                        {
                            released_values.insert(v);
                        }
                    }
                }
                _ => {}
            }
        }

        if let Some(syntax) = body.syntax.body() {
            jaic::ast::walk::walk(&syntax.stmts, &mut |node, _| {
                if let Some(expr) = node.expr()
                    && let jaic::ast::ExprKind::Member(base, member) = &expr.kind
                {
                    member_spans.insert(member.span, base.span);
                }

                if let Some(stmt) = node.stmt()
                    && let jaic::ast::StmtKind::Assign {
                        lhs,
                        rhs,
                        ..
                    } = &stmt.kind
                    && lhs.len() == 1
                    && rhs.len() == 1
                {
                    store_spans.insert(stmt.span, rhs[0].span);
                }

                true
            });
        }

        let boxed = boxed::holders(cx, body, places, &locals);

        Self {
            cx,
            summaries,
            locals,
            boxed,
            parameters,
            returns,
            released_values,
            value_spans,
            store_spans,
            member_spans,
            stack: body.stack_places.iter().copied().collect(),
        }
    }

    pub(super) fn member_read_span(&self, span: Span) -> Span {
        self.member_spans.get(&span).copied().unwrap_or(span)
    }

    pub(super) fn result_place(&self, value: Val) -> bool {
        self.returns.contains(&value)
    }

    pub(super) fn resource_load(&self, value: Val) -> bool {
        self.released_values.contains(&value)
    }

    fn long_lived(&self, places: &Places, p: usize) -> bool {
        !self.returns.contains(&places.paths[p].0.0)
            && (places.unresolved(p) || !self.stack.contains(&places.paths[p].0.0))
    }

    pub(super) fn operations(
        &self,
        event: &Event,
        places: &mut Places,
        cells: &mut Cells,
        resolver: &mut Resolver<'_>,
    ) -> Vec<Op> {
        let cx = self.cx;
        let mut ops = Vec::new();

        match event {
            Event::Parameter {
                incoming,
                ty,
                span,
                ..
            } if cx.compiler.ty.types.is_pointer(*ty) => {
                ops.push(Op::Seed {
                    possible: false,
                    cell: cells.id(Cell::Value(*incoming)),
                    origin: Origin::Incoming,
                    span: *span,
                });
            }
            Event::Address {
                place,
                ty,
                span,
            } => {
                let p = places.place(*place, *ty);

                if let Some(scope) = self.locals.get(&places.paths[p].0.0).copied() {
                    if !places.unresolved(p) {
                        ops.push(Op::Seed {
                            possible: false,
                            cell: cells.id(Cell::Value(*place)),
                            origin: Origin::Stack(scope),
                            span: *span,
                        });
                    }
                } else if self.parameters.contains(place) {
                    // The address is that of the callee's by-value parameter copy.
                    ops.push(Op::Seed {
                        possible: false,
                        cell: cells.id(Cell::Value(*place)),
                        origin: Origin::Stack(ScopeId(u32::MAX)),
                        span: *span,
                    });
                }
            }
            Event::View {
                value,
                source,
                from,
                to,
                span,
            } if matches!(
                cx.compiler.ty.types.kind(*from),
                TypeKind::Array {
                    kind: jaic::types::ArrayKind::Fixed(_),
                    ..
                }
            ) =>
            {
                let p = places.place(*source, *from);

                if !places.unresolved(p)
                    && let Some(scope) = self.locals.get(&places.paths[p].0.0).copied()
                {
                    ops.push(Op::Seed {
                        possible: false,
                        cell: cells.id(Cell::Place(places.place(*value, *to))),
                        origin: Origin::Stack(scope),
                        span: *span,
                    });
                }
            }
            Event::Borrow {
                value,
                region,
                region_ty,
                span,
            } => {
                let p = places.place(*region, *region_ty);

                if let Some(scope) = self.locals.get(&places.paths[p].0.0).copied()
                    && !places.unresolved(p)
                    && matches!(
                        cx.compiler.ty.types.kind(*region_ty),
                        TypeKind::Array {
                            kind: jaic::types::ArrayKind::Fixed(_),
                            ..
                        }
                    )
                {
                    ops.push(Op::Seed {
                        possible: false,
                        cell: cells.id(Cell::Value(*value)),
                        origin: Origin::Stack(scope),
                        span: *span,
                    });
                }
            }
            Event::Field {
                base: LifetimeOperand::Place(base),
                result: LifetimeOperand::Value(value),
                descriptor: true,
                base_ty,
                result_ty,
                name,
                span,
                ..
            } if name.as_str() == "data"
                && matches!(
                    cx.compiler.ty.types.kind(*base_ty),
                    TypeKind::Array {
                        kind: jaic::types::ArrayKind::Fixed(_),
                        ..
                    }
                ) =>
            {
                let p = places.place(*base, *base_ty);

                if let Some(scope) = self.locals.get(&places.paths[p].0.0).copied()
                    && !places.unresolved(p)
                {
                    ops.push(Op::Seed {
                        possible: false,
                        cell: cells.id(Cell::Value(*value)),
                        origin: Origin::Stack(scope),
                        span: self
                            .value_spans
                            .get(&(*value, *result_ty))
                            .copied()
                            .unwrap_or(*span),
                    });
                }
            }
            Event::BoxAny {
                value,
                place,
                ty,
                temporary,
                span,
            } => {
                let origin = boxed::origin(self, places, *value, *place, *ty, *temporary, *span);

                if let Some(origin) = origin {
                    ops.push(Op::Seed {
                        possible: false,
                        cell: cells.id(Cell::Place(places.place(*value, TypeId::ANY))),
                        origin,
                        span: *span,
                    });
                }
            }
            Event::ScopeEnd {
                scope,
                span,
            } => ops.push(Op::ends(What::Scope(*scope), *span)),
            Event::StatementEnd {
                span,
            } => ops.push(Op::ends(What::Statement(*span), *span)),
            Event::Return {
                value,
                index,
                ty,
                span,
                ..
            } => {
                ops.push(Op::Return {
                    cell: value_cell(cx, places, cells, *value, *ty),
                    span: *span,
                    result: *index,
                });

                if cx.compiler.ir_ty(*ty).is_none() {
                    let parent = places.place(*value, *ty);

                    for child in places.descendants(parent) {
                        ops.push(Op::Return {
                            cell: cells.id(Cell::Place(child)),
                            span: *span,
                            result: *index,
                        });
                    }
                }
            }
            Event::Store {
                ..
            } => ops.extend(self.store_escapes(event, places, cells, resolver)),
            Event::Call {
                callee,
                args,
                results,
                span,
                expands: false,
                ..
            } => {
                ops.extend(self.call(
                    Call {
                        callee,
                        event,
                        args,
                        results,
                        span,
                    },
                    places,
                    cells,
                    resolver,
                ));
            }
            Event::IndirectCall {
                allocator: false,
                args,
                results,
                span,
                ..
            } => {
                const INDIRECT: ProcId = ProcId(u32::MAX);
                ops.extend(self.call(
                    Call {
                        callee: &INDIRECT,
                        event,
                        args,
                        results,
                        span,
                    },
                    places,
                    cells,
                    resolver,
                ));
            }
            Event::IndirectCall {
                allocator: true, ..
            } => ops.extend(self.allocation(event, places, cells, resolver)),
            _ => {}
        }

        ops
    }
}

impl Reports {
    pub(super) fn sorted(mut self) -> Self {
        for findings in [
            &mut self.use_after_free,
            &mut self.double_free,
            &mut self.returned_local_address,
            &mut self.temp_storage_escape,
        ] {
            findings.sort_by_key(|f| f.start);
            findings.dedup_by_key(|f| f.start);
        }

        self
    }
}

/// The findings of a candidate that was followed to `states`.
pub(super) fn emit(sweep: &Sweep<'_>, body: &LifetimeBody, states: &States<'_>, out: &mut Reports) {
    let candidate = sweep.candidate;
    let index = &sweep.model.built.index;
    // Where the pointer a load reads came from. Only labels use it; the proof is unchanged.
    let site = match sweep.model.built.blocks[candidate.block].op {
        Op::PointerLoad(_, source, ..) => index.allocation_site(source),
        _ => None,
    };
    let proof = Proof {
        cx: sweep.cx,
        body,
        sweep,
        model: sweep.model,
        kind: candidate.origin,
        origin: site.unwrap_or(candidate.span),
        states,
    };

    proof.emit(out);
    retained::emit(proof, out);
}

/// Only the expansion root shares its caller lifetime; explicit nested blocks do not.
fn storage_scope(body: &LifetimeBody, mut scope: ScopeId) -> ScopeId {
    for _ in 0..64 {
        let Some((_, caller)) = body.macro_owners.iter().find(|(root, _)| *root == scope) else {
            break;
        };

        scope = *caller;
    }

    scope
}
