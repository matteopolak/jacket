//! Shared semantic-CFG analysis for released resources and escaping storage.
//! Each candidate follows only its copy closure; joins preserve uncertainty.
use std::collections::{BTreeMap, VecDeque};
use std::ops::ControlFlow;

use jaic::fxhash::{HashMap, HashSet};
use jaic::ide::IdeFacts;
use jaic::ide::lifetimes::{
    LifetimeArgument, LifetimeBody, LifetimeEvent as Event, LifetimeOperand,
};
use jaic::ir::Val;
use jaic::sema::{ProcId, ScopeId, procs::BodyState};
use jaic::source::Span;
use jaic::types::{TypeId, TypeKind};

use super::{Block, Cell, Cells, DEAD, LIVE, Model, Op as CfgOp, Procedure, UNKNOWN};
use crate::rules::lifetime_places::Places;
use crate::rules::lifetime_summary::{Kind as EffectKind, Prepared, Resolver, Root, Summaries};
use crate::{Finding, syntax::Cx};

mod addresses;
mod boxed;
mod calls;
mod diagnostics;
mod kills;
mod quiescent;
mod retained;
mod retained_witness;
mod stores;
mod temporary;
mod witnesses;
use diagnostics::{Proof, emit};
use kills::kills;
use quiescent::FreeSpans;

use super::region::{Graph, States};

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

#[derive(Clone, Debug)]
pub(super) enum Op {
    /// A load of a dynamic array's data: released when the array's storage was (`source`, the
    /// array's data place, which the release kills).
    Inherit {
        target: usize,
        source: usize,
    },
    Read {
        cell: usize,
        span: Span,
        /// For a read made by a callee, the member chains it may read through the value; `None`
        /// means the whole pointee (a read in this body, or a callee that can't be narrowed).
        members: Option<Vec<Vec<jaic::intern::Sym>>>,
    },
    Seed {
        possible: bool,
        cell: usize,
        origin: Origin,
        span: Span,
    },
    Free {
        cell: usize,
        span: Span,
        callee: ProcId,
        /// Only what the value owns is released, so the value itself stays usable.
        contents: bool,
        /// With `contents`, the member chains holding the released storage; `None` means unknown.
        fields: Option<Vec<Vec<jaic::intern::Sym>>>,
        /// The release of a dynamic array's data pointer, made up beside the release of its
        /// storage (`Origin::Released`): it says nothing about any other value.
        data: bool,
    },
    FreeRegion {
        region: usize,
        cell: usize,
        span: Span,
        /// The callee frees this place and then replaces it, so the release is of what the place
        /// held before the call and comes before the replacement.
        first: bool,
    },
    Return {
        cell: usize,
        span: Span,
        result: usize,
    },
    Escape {
        cell: usize,
        span: Span,
        pointer: bool,
        target: usize,
        store: bool,
        temporary_target: bool,
        parameter_target: bool,
    },
    ScopeEnd(ScopeId, Span),
    StatementEnd(Span),
    Reset(Span),
    Mark(usize),
    Restore(usize, Span),
    Exit,
    MayFree {
        cell: usize,
        span: Span,
    },
    MayRegion {
        region: usize,
        cells: Vec<usize>,
        span: Span,
    },
    MayReset(Span),
    MayRestore(usize, Span),
    Advance(ProcId, Span),
    MayAdvance(ProcId, Span),
}

#[derive(Default)]
pub(crate) struct Reports {
    pub use_after_free: Vec<Finding>,
    pub double_free: Vec<Finding>,
    pub returned_local_address: Vec<Finding>,
    pub temp_storage_escape: Vec<Finding>,
    external_primary: usize,
    /// Blocks visited by the per-candidate dataflow, over every candidate.
    sweep_blocks: usize,
    fast_quiet: usize,
    /// Releasing operations looked at to prove candidates quiet, over every candidate.
    quiet_checks: usize,
    covered_fresh_loads: usize,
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
                    locals.insert(*place, addresses::storage_scope(body, *scope));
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
            } => ops.push(Op::ScopeEnd(*scope, *span)),
            Event::StatementEnd {
                span,
            } => ops.push(Op::StatementEnd(*span)),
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

/// `use_after_free`, `double_free`, `returned_local_address` and `temp_storage_escape` over the
/// procedures of a file, one at a time (see [`super::findings`]).
pub(super) struct Resources {
    reports: Reports,
    bodies: usize,
    contracts: usize,
    cfgs: usize,
    solved: usize,
    bytes: usize,
    rejected: BTreeMap<&'static str, usize>,
    rejected_candidates: BTreeMap<&'static str, usize>,
}

impl Resources {
    pub(super) fn new(cx: &Cx, facts: &IdeFacts, bodies: &[&LifetimeBody]) -> Self {
        let mut checked = HashSet::default();
        let contracts = cx
            .compiler
            .pr
            .procs
            .iter()
            .filter(|p| p.span.file == cx.file && !p.is_poly && !p.lit.has_body())
            .count();
        let mut rejected = BTreeMap::new();

        for site in &cx.procs {
            for &id in cx.compiler.ide_procs_with_header(site.header.span).iter() {
                let p = &cx.compiler.pr.procs[id.0 as usize];

                if p.is_poly || p.is_macro {
                    continue;
                }

                if !p.lit.has_body() {
                    continue;
                }

                if !checked.insert(id) {
                    continue;
                }

                if !facts.lifetime_bodies.contains_key(&id) {
                    if jacket_config::env::LIFETIME_STATS.is_set() {
                        eprintln!(
                            "lifetime-body-rejection {}",
                            serde_json::json!({"file":cx.compiler.src.sources.get(cx.file).path.to_string(),"name":p.name.as_str(),"start":p.span.start,"end":p.span.end,"state":format!("{:?}",p.body_state),"instance":p.bindings.is_some()})
                        );
                    }

                    *rejected
                        .entry(if p.body_state == BodyState::Done {
                            "missing-sidecar"
                        } else if p.body_state == BodyState::NotNeeded && p.bindings.is_some() {
                            "unselected-overload-instance"
                        } else {
                            "failed-or-unchecked"
                        })
                        .or_default() += 1;
                }
            }
        }


        checked.extend(bodies.iter().map(|body| body.procedure));

        Self {
            reports: Reports::default(),
            bodies: checked.len(),
            contracts,
            cfgs: 0,
            solved: 0,
            bytes: 0,
            rejected,
            rejected_candidates: BTreeMap::new(),
        }
    }

    pub(super) fn body<'a>(&mut self, cx: &Cx<'a>, procedure: &Procedure<'a>) -> ControlFlow<()> {
        let Self {
            reports,
            cfgs,
            solved,
            bytes,
            rejected,
            rejected_candidates,
            ..
        } = self;
        let (body, summaries) = (procedure.body, procedure.summaries);

        let proc = &cx.compiler.pr.procs[body.procedure.0 as usize];

        if proc.body_state != BodyState::Done || !std::sync::Arc::ptr_eq(&proc.lit, &body.syntax) {
            *rejected.entry("failed-or-obsolete").or_default() += 1;
            return ControlFlow::Continue(());
        }

        *cfgs += 1;
        let trace = jacket_config::env::LIFETIME_STATS.is_set()
            && body.blocks.iter().map(|b| b.events.len()).sum::<usize>() > 5000;
        let started = jaic::platform::Stopwatch::start();

        if trace {
            eprintln!(
                "lifetime-resource-body begin file={} proc={} name={} events={}",
                cx.compiler.src.sources.get(cx.file).path,
                body.procedure.0,
                proc.name,
                body.blocks.iter().map(|b| b.events.len()).sum::<usize>()
            );
        }

        *bytes += body.vector_bytes();
        let prepared = procedure.prepared(cx);
        let built = procedure.built(cx);

        if jaic::interrupt::fired() {
            return ControlFlow::Break(());
        }

        let mut places = built.places.clone();
        let cells = built.cells.clone();
        let chains = built.chains.clone();
        let blocks = built.blocks.clone();

        if trace {
            eprintln!(
                "lifetime-resource-body cfg proc={} blocks={} cells={} wall_ms={:.3}",
                body.procedure.0,
                blocks.len(),
                cells.ids.len(),
                started.elapsed().as_secs_f64() * 1000.0
            );
        }

        let forward = super::copy_targets(cells.ids.len(), &blocks);
        let exposed = addresses::exposed(cx, body, prepared, summaries, &mut places);

        if trace {
            eprintln!(
                "lifetime-resource-body addresses proc={} wall_ms={:.3}",
                body.procedure.0,
                started.elapsed().as_secs_f64() * 1000.0
            );
        }

        let model = Model {
            places,
            cells,
            exposed,
            blocks,
            forward,
            chains,
        };
        let observable = quiescent::observable(&model);
        let operations = quiescent::Index::new(&model);
        let graph = Graph::new(&model.blocks);
        let clearing = graph.numbers(operations.barriers().iter().copied());
        let covered = quiescent::covered_loads(&model);
        let mut traced_candidates = 0;

        for (candidate, block) in model.blocks.iter().enumerate() {
            if jaic::interrupt::should_stop() {
                return ControlFlow::Break(());
            }

            if covered[candidate] {
                *solved += 1;
                reports.covered_fresh_loads += 1;

                continue;
            }

            if matches!(
                block.op,
                CfgOp::Resource(Op::Seed { .. })
                    | CfgOp::PointerLoad(..)
                    | CfgOp::Borrow(..)
                    | CfgOp::ElementBorrow(..)
            ) {
                if let Some((_, _, _, Some(region))) = self::candidate(block) {
                    let reason = if model.places.unresolved(region)
                        && !model.places.stable_projection(region)
                    {
                        Some("indirect-region")
                    } else if super::is_exposed(&model.places, &model.exposed, region) {
                        Some("address-exposed")
                    } else {
                        None
                    };

                    if let Some(reason) = reason {
                        *rejected_candidates.entry(reason).or_default() += 1;
                        continue;
                    }
                }

                if trace {
                    traced_candidates += 1;

                    if traced_candidates < 10 || traced_candidates % 100 == 0 {
                        eprintln!(
                            "lifetime-resource-body candidate proc={} candidate={} ordinal={} wall_ms={:.3}",
                            body.procedure.0,
                            candidate,
                            traced_candidates,
                            started.elapsed().as_secs_f64() * 1000.0
                        );
                    }
                }

                *solved += usize::from(solve(
                    cx,
                    body,
                    &model,
                    candidate,
                    &observable,
                    (&operations, &graph, &clearing),
                    reports,
                ));
            }
        }

        if trace {
            eprintln!(
                "lifetime-resource-body end proc={} candidates={} wall_ms={:.3}",
                body.procedure.0,
                traced_candidates,
                started.elapsed().as_secs_f64() * 1000.0
            );
        }

        ControlFlow::Continue(())
    }

    pub(super) fn finish(mut self, cx: &Cx) -> Reports {
        for findings in [
            &mut self.reports.use_after_free,
            &mut self.reports.double_free,
            &mut self.reports.returned_local_address,
            &mut self.reports.temp_storage_escape,
        ] {
            findings.sort_by_key(|f| f.start);
            findings.dedup_by_key(|f| f.start);
        }

        if jacket_config::env::LIFETIME_STATS.is_set() {
            let rank = |map: BTreeMap<&'static str, usize>| {
                let mut entries: Vec<_> = map.into_iter().collect();

                entries.sort_by_key(|(r, n)| (std::cmp::Reverse(*n), *r));
                entries
            };

            eprintln!(
                "lifetime-resource-stats file={} bodies={} contracts={} cfgs={} candidates={} sidecar_bytes={} rejected={:?} rejected_candidates={:?} use_after_free={} double_free={} stack_escapes={} temp_escapes={} external_primary={} sweep_blocks={} fast_quiet={} quiet_checks={} covered_fresh_loads={}",
                cx.compiler.src.sources.get(cx.file).path,
                self.bodies,
                self.contracts,
                self.cfgs,
                self.solved,
                self.bytes,
                rank(self.rejected),
                rank(self.rejected_candidates),
                self.reports.use_after_free.len(),
                self.reports.double_free.len(),
                self.reports.returned_local_address.len(),
                self.reports.temp_storage_escape.len(),
                self.reports.external_primary,
                self.reports.sweep_blocks,
                self.reports.fast_quiet,
                self.reports.quiet_checks,
                self.reports.covered_fresh_loads
            );
        }


        self.reports
    }
}

/// The cells of `place` and of everything under it.
pub(super) fn selected(model: &Model, place: usize) -> impl Iterator<Item = usize> + '_ {
    std::iter::once(place)
        .chain(model.places.descendants(place))
        .filter_map(|p| model.cells.ids.get(&Cell::Place(p)).copied())
}

fn inside(cx: &Cx, child: ScopeId, parent: ScopeId) -> bool {
    let mut current = Some(child);

    while let Some(scope) = current {
        if scope == parent {
            return true;
        }

        current = cx
            .compiler
            .ns
            .scopes
            .get(scope.0 as usize)
            .and_then(|s| s.parent);
    }

    false
}

fn contains(outer: Span, inner: Span) -> bool {
    outer.file == inner.file && outer.start <= inner.start && outer.end >= inner.end
}

fn candidate(block: &Block) -> Option<(usize, Origin, Span, Option<usize>)> {
    match block.op {
        CfgOp::Resource(Op::Seed {
            cell,
            origin,
            span,
            ..
        }) => Some((cell, origin, span, None)),
        CfgOp::PointerLoad(cell, _, region, span) => {
            Some((cell, Origin::Incoming, span, Some(region)))
        }
        CfgOp::Borrow(cell, region, span) | CfgOp::ElementBorrow(cell, region, _, _, span) => {
            Some((cell, Origin::Incoming, span, Some(region)))
        }
        _ => None,
    }
}

/// Gives `target` what is known of `source`, with `marks` its mark too.
fn inherit(state: &mut [u8], target: Option<usize>, source: Option<usize>, marks: usize) {
    if let (Some(target), Some(source)) = (target, source) {
        state[target] = state[source];

        if marks > 0 {
            state[target + marks] = state[source + marks];
        }
    }
}

/// Stores what a copy took: each target's value, and with `marks` after the values, its mark.
fn store_copies(state: &mut [u8], copied: &[(usize, u8, u8)], marks: usize) {
    for &(target, value, mark) in copied {
        state[target] = value;

        if marks > 0 {
            state[target + marks] = mark;
        }
    }
}

/// Marks every live value dead, and where `op` only may release, still live too.
fn release(values: &mut [u8], op: &Op) {
    for value in values {
        if *value & LIVE != 0 {
            *value = if matches!(
                op,
                Op::MayFree { .. }
                    | Op::MayRegion { .. }
                    | Op::MayReset(_)
                    | Op::MayRestore(..)
                    | Op::MayAdvance(..)
            ) {
                *value | DEAD
            } else {
                (*value & !LIVE) | DEAD
            };
        }
    }
}

/// The cells the values of `starts` are copied into, and for a temporary's origin those the
/// watermarks are in, each with its place in a state.
fn copy_closure(
    model: &Model,
    operations: &quiescent::Index,
    starts: [Option<usize>; 2],
    kind: Origin,
) -> HashMap<usize, usize> {
    let mut relevant = HashMap::default();
    let mut queue: VecDeque<_> = starts.into_iter().flatten().collect();

    if matches!(kind, Origin::Temporary) {
        queue.extend(operations.marks());
    }

    while let Some(cell) = queue.pop_front() {
        if relevant.contains_key(&cell) {
            continue;
        }

        relevant.insert(cell, relevant.len());
        queue.extend(&model.forward[cell]);
    }

    relevant
}

fn solve(
    cx: &Cx,
    body: &LifetimeBody,
    model: &Model,
    seed: usize,
    observable: &[bool],
    (operations, graph, clearing): (&quiescent::Index, &Graph, &[usize]),
    out: &mut Reports,
) -> bool {
    let Some((first, origin_kind, origin, region)) = candidate(&model.blocks[seed]) else {
        return false;
    };

    if operations.independent_quiet(origin_kind) {
        out.fast_quiet += 1;
        return true;
    }

    let source = match model.blocks[seed].op {
        CfgOp::PointerLoad(_, source, ..) => Some(source),
        _ => None,
    };
    let relevant = copy_closure(model, operations, [Some(first), source], origin_kind);
    let index = |cell: usize| relevant.get(&cell).copied();

    if !operations.used(&relevant) {
        return false;
    }

    if quiescent::quiet(
        cx,
        model,
        (origin_kind, region),
        &relevant,
        observable,
        operations,
        &mut out.quiet_checks,
    ) {
        out.fast_quiet += 1;
        return true;
    }

    let exposed = exposed_cells(model, &relevant);
    let width = relevant.len();
    // Only a temporary's reset reads the marks, so no other origin carries them.
    let born = retained::born(width, origin_kind);
    let marks = born - width;
    let tokens = retained::tokens(operations.tokens(), born + 1);
    // Before the seed every cell is unknown, which no operation changes; only a task token or
    // a temporary's watermark makes the states ahead of the seed differ from the entry's.
    // A task's state also changes at decisions, so with one the sweep visits every block.
    let touched = tokens
        .is_empty()
        .then(|| operations.touched(cx, model, origin_kind, region, &relevant, seed));
    let scope = if tokens.is_empty() && !matches!(origin_kind, Origin::Temporary) {
        graph.scope(
            &model.blocks,
            seed,
            operations.observations(relevant.keys()),
            touched,
        )
    } else {
        graph.whole(touched)
    };
    let (mut states, mut queue) = scope.begin(graph, vec![UNKNOWN; born + 1 + tokens.len()]);

    // The state of the block being visited, reused from one block to the next.
    let mut state = Vec::new();
    let mut copied = Vec::new();

    while let Some(i) = queue.pop_front() {
        out.sweep_blocks += 1;
        state.clear();
        state.extend_from_slice(states.visited(i).unwrap());

        match &model.blocks[i].op {
            // A dynamic array's released data is its own value's business only.
            CfgOp::Resource(Op::Seed {
                origin: Origin::Released,
                ..
            }) if !matches!(origin_kind, Origin::Released) => {}
            CfgOp::Borrow(target, ..)
            | CfgOp::ElementBorrow(target, ..)
            | CfgOp::Resource(Op::Seed {
                cell: target, ..
            }) => {
                if i == seed
                    && matches!(
                        origin_kind,
                        Origin::Heap | Origin::Temporary | Origin::Released
                    )
                {
                    // Each execution creates a new generation. Retain already-dead aliases,
                    // but do not make old live aliases refer to this fresh allocation.
                    retained::new_generation(&mut state, width, origin_kind);
                }

                if let Some(target) = index(*target) {
                    state[target] = if i == seed {
                        addresses::seed_state(&model.blocks[seed].op)
                    } else {
                        UNKNOWN
                    };
                }

                if i == seed {
                    state[born] = LIVE;
                }
            }
            CfgOp::PointerLoad(target, source, ..) => {
                if let Some(target) = index(*target) {
                    let value = addresses::loaded_state(
                        model,
                        *source,
                        index(*source).map_or(UNKNOWN, |s| state[s]),
                    );

                    state[target] = if i == seed && value == UNKNOWN {
                        LIVE
                    } else {
                        value
                    };

                    if i == seed {
                        if let Some(source) = index(*source) {
                            state[source] = state[target];
                        }

                        state[born] = LIVE;
                    }
                }
            }
            CfgOp::Define(target) => addresses::define(&mut state, index(*target)),
            CfgOp::Copy(pairs) => {
                copied.clear();
                copied.extend(pairs.iter().filter_map(|(t, s)| {
                    Some((
                        index(*t)?,
                        index(*s).map_or(UNKNOWN, |s| state[s]),
                        index(*s).map_or(UNKNOWN, |s| state[s + marks]),
                    ))
                }));

                store_copies(&mut state, &copied, marks);
            }
            CfgOp::Replace(place) => {
                for cell in selected(model, *place) {
                    if let Some(cell) = index(cell) {
                        state[cell] = UNKNOWN;
                    }
                }

                if region.is_some_and(|r| model.places.contains(*place, r)) {
                    for value in &mut state[..width] {
                        *value = (*value & DEAD)
                            | if *value & (LIVE | UNKNOWN) != 0 {
                                UNKNOWN
                            } else {
                                0
                            };
                    }
                }
            }
            CfgOp::Select(place) => {
                for cell in selected(model, *place) {
                    if let Some(cell) = index(cell) {
                        state[cell] = UNKNOWN;
                    }
                }
            }
            CfgOp::Resource(Op::Inherit {
                target,
                source,
            }) => inherit(&mut state, index(*target), index(*source), marks),
            CfgOp::Barrier => state[..width].fill(UNKNOWN),
            CfgOp::Resource(op) if kills(cx, op, origin_kind, region, &state[..=born], &index) => {
                release(&mut state[..width], op);
            }
            CfgOp::Resource(Op::Mark(cell)) if matches!(origin_kind, Origin::Temporary) => {
                if let Some(cell) = index(*cell) {
                    state[cell + width] = if state[born] == UNKNOWN {
                        DEAD
                    } else {
                        LIVE
                    };
                }
            }
            CfgOp::Task(op) => retained::transfer(cx, op, &tokens, &index, &mut state),
            _ => {}
        }

        for &id in &exposed {
            state[id] = UNKNOWN;
        }

        let cleared = state[..width].iter().all(|&v| v == UNKNOWN);

        for &next in &model.blocks[i].next {
            let Some(to) = scope.step(
                &mut states,
                next,
                if cleared {
                    &[]
                } else {
                    clearing
                },
            ) else {
                continue;
            };

            let changed = if let CfgOp::Decision(_, yes, _, Some(token), _) = model.blocks[i].op
                && next == yes
                && let Some(&at) = tokens.get(&token)
            {
                let mut outgoing = state.clone();

                outgoing[at] = UNKNOWN;
                states.join(to, &outgoing)
            } else {
                states.join(to, &state)
            };

            if changed {
                queue.push_back(to);
            }
        }
    }

    let proof = Proof {
        cx,
        body,
        model,
        kind: origin_kind,
        seed,
        origin: allocation_site(model, operations, seed).unwrap_or(origin),
        region,
        relevant: &relevant,
        states: &states,
        frees: operations.frees(),
    };

    emit(proof, out);
    retained::emit(proof, &tokens, out);
    true
}

/// The dense indexes of the relevant cells whose storage an address was taken of.
fn exposed_cells(model: &Model, relevant: &HashMap<usize, usize>) -> Vec<usize> {
    if model.exposed.is_empty() {
        return Vec::new();
    }

    relevant
        .iter()
        .filter_map(|(&id, &dense)| {
            let Cell::Place(p) = model.cells.values[id] else {
                return None;
            };

            super::is_exposed(&model.places, &model.exposed, p).then_some(dense)
        })
        .collect()
}

/// Where the pointer a load reads came from: the one allocating call whose result is stored
/// into the loaded place. Only labels use it; the proof is unchanged.
fn allocation_site(model: &Model, operations: &quiescent::Index, seed: usize) -> Option<Span> {
    let CfgOp::PointerLoad(_, source, ..) = model.blocks[seed].op else {
        return None;
    };
    let &[from] = operations.sources(source) else {
        return None;
    };
    let &[site] = operations.heap_seeds(from) else {
        return None;
    };

    Some(site)
}
