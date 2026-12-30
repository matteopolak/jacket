//! Lower selected events into common storage, resource and logical-element operations.
use std::cell::OnceCell;

use jaic::ir::Val;

use super::super::lifetime_summary::Site as SummarySite;
use super::effects::Effect;
use super::exposed::exposed;
use super::index::{Index, covered_loads};
use super::region::Graph;
use super::{
    Action, Block, Borrow, Cell, Cells, Cx, End, Event, Facts, HashMap, HashSet, Kind,
    LifetimeBody, LifetimeOperand, Mutation, Op, Part, Places, Prepared, Projection, Release,
    Resolver, Selector, Site, Span, Summaries, TypeId, What, resizable, resources, view,
};

/// One procedure's lowered CFG with the places, cells and call chains its operations name, and
/// what every candidate asks about it.
pub(super) struct Built {
    pub(super) blocks: Vec<Block>,
    pub(super) places: Places,
    pub(super) cells: Cells,
    pub(super) chains: HashMap<(Span, usize), Vec<(Span, bool)>>,
    pub(super) graph: Graph,
    pub(super) index: Index,
    /// `index.clearing` as the numbers of `graph`.
    pub(super) clearing: Vec<usize>,
    /// For each cell, the cells that receive a copy of it.
    pub(super) forward: Vec<Vec<usize>>,
    /// See [`covered_loads`].
    pub(super) covered: Vec<bool>,
    /// The places whose address went where the analysis cannot follow it.
    pub(super) exposures: HashSet<usize>,
}

/// One procedure's prepared definitions and CFG, made when the first rule asks and read by
/// every rule after it (see `super::findings`).
pub(super) struct Procedure<'a> {
    pub(super) body: &'a LifetimeBody,
    pub(super) summaries: &'a Summaries,
    prepared: OnceCell<Prepared<'a>>,
    built: OnceCell<Built>,
}

impl<'a> Procedure<'a> {
    pub(super) fn new(body: &'a LifetimeBody, summaries: &'a Summaries) -> Self {
        Self {
            body,
            summaries,
            prepared: OnceCell::new(),
            built: OnceCell::new(),
        }
    }

    pub(super) fn prepared(&self, cx: &Cx<'a>) -> &Prepared<'a> {
        self.prepared
            .get_or_init(|| Prepared::for_body(cx.compiler, self.body, self.summaries))
    }

    /// The CFG. After a stop request (`jaic::interrupt`) it may be incomplete; the caller
    /// must check `jaic::interrupt::fired()` before using it.
    pub(super) fn built(&self, cx: &Cx<'a>) -> &Built {
        self.built.get_or_init(|| cfg(cx, self))
    }
}

fn cfg<'a>(cx: &Cx<'a>, procedure: &Procedure<'a>) -> Built {
    let body = procedure.body;
    let mut places = Places::new(cx.compiler, body);
    let mut cells = Cells::default();
    let mut chains = HashMap::default();
    let blocks = build(
        cx,
        body,
        procedure.prepared(cx),
        &mut places,
        &mut cells,
        procedure.summaries,
        &mut chains,
    );

    if jacket_config::env::LIFETIME_STATS.is_set() {
        eprintln!(
            "lifetime-cfg-build file={} proc={} events={} blocks={}",
            cx.compiler.src.sources.get(cx.file).path,
            body.procedure.0,
            body.blocks.iter().map(|b| b.events.len()).sum::<usize>(),
            blocks.len()
        );
    }

    let graph = Graph::new(&blocks);
    let index = Index::new(&blocks, &places, &cells);
    let exposures = exposed(cx, procedure, &mut places);

    Built {
        clearing: graph.numbers(index.clearing.iter().copied()),
        forward: copy_targets(cells.ids.len(), &blocks),
        covered: covered_loads(&blocks),
        blocks,
        places,
        cells,
        chains,
        graph,
        index,
        exposures,
    }
}

fn copy_targets(cells: usize, blocks: &[Block]) -> Vec<Vec<usize>> {
    let mut forward = vec![Vec::new(); cells];

    for (_, effect) in blocks.iter().flat_map(|b| b.op.effects()) {
        match effect {
            Effect::Loads(target, source) => forward[source].push(target),
            Effect::Copies(pairs) => {
                for &(target, source) in pairs {
                    forward[source].push(target);
                }
            }
            _ => {}
        }
    }

    forward
}

fn build(
    cx: &Cx,
    body: &LifetimeBody,
    prepared: &Prepared<'_>,
    places: &mut Places,
    cells: &mut Cells,
    summaries: &Summaries,
    chains: &mut HashMap<(Span, usize), Vec<(Span, bool)>>,
) -> Vec<Block> {
    let mut resolver = Resolver::for_prepared(cx.compiler, body, prepared, summaries);
    let tasks = super::tasks::Builder::new(cx, body, summaries, places, &mut resolver);
    let resources = resources::Builder::new(cx, body, summaries, places);
    let mut builder = Builder {
        cx,
        places,
        cells,
        summaries,
        chains,
        resolver,
        tasks,
        resources,
        elements: Facts::new(cx.compiler, body),
        grown: HashMap::default(),
        array_data: HashMap::default(),
        address_queries: address_queries(cx, body, summaries),
    };
    let mut blocks: Vec<_> = body
        .blocks
        .iter()
        .map(|_| Block {
            op: Op::Nop,
            next: Vec::new(),
            site: None,
        })
        .collect();
    let mut ranges = vec![Vec::new(); body.blocks.len()];

    for range in &body.source_ranges {
        ranges[range.block].push(range);
    }

    for (i, block) in body.blocks.iter().enumerate() {
        if jaic::interrupt::should_stop() {
            return blocks;
        }

        let mut previous = i;
        let mut range_index = 0;

        for (ordinal, event) in block.events.iter().enumerate() {
            while ranges[i]
                .get(range_index)
                .is_some_and(|r| r.end_event <= ordinal)
            {
                range_index += 1;
            }

            let site = ranges[i]
                .get(range_index)
                .filter(|r| r.first_event <= ordinal && ordinal < r.end_event)
                .map(|r| r.site);
            let ops = builder.operations(
                event,
                Site {
                    block: i,
                    event: ordinal,
                },
            );

            for op in ops {
                let index = blocks.len();

                blocks.push(Block {
                    op,
                    next: Vec::new(),
                    site,
                });

                if !matches!(blocks[previous].op, Op::Stop) {
                    blocks[previous].next.push(index);
                }

                previous = index;
            }
        }

        if block.normal_return && !matches!(blocks[previous].op, Op::Stop) {
            let index = blocks.len();

            blocks.push(Block {
                op: Op::Exit,
                next: Vec::new(),
                site: None,
            });
            blocks[previous].next.push(index);
            previous = index;
        }

        if !matches!(blocks[previous].op, Op::Stop) {
            blocks[previous].next.clone_from(&block.successors);
        }
    }

    let mut blocks = super::paths::feasible_paths(blocks, body);

    super::capacity::refine(cx, body, &mut blocks);
    blocks
}

/// The cell that holds the data pointer of the dynamic array `region`, as far as releases go.
fn data_cell(places: &mut Places, cells: &mut Cells, region: usize) -> usize {
    let data = places.project(region, Projection::Field(jaic::intern::Sym::intern("data")));

    cells.id(Cell::Place(data))
}

/// The array `region`'s storage is released at `span`: its data pointer now dangles.
fn release_data(places: &mut Places, cells: &mut Cells, region: usize, span: Span) -> [Op; 2] {
    let cell = data_cell(places, cells, region);

    [
        Op::Seed {
            possible: false,
            cell,
            origin: resources::Origin::Released,
            span,
        },
        Op::ends(
            What::Value(Release {
                cell,
                callee: jaic::sema::ProcId(u32::MAX),
                contents: false,
                fields: None,
                data: true,
            }),
            span,
        ),
    ]
}

/// `target`, just borrowed from the array `region`, dangles if the array's storage was released.
fn inherit_release(places: &mut Places, cells: &mut Cells, region: usize, target: usize) -> Op {
    Op::Inherit((target, data_cell(places, cells, region)))
}

/// `target` points at the element of an array that `value` does, when that is known.
fn element_borrow(
    places: &mut Places,
    elements: &Facts<'_>,
    (target, value): (usize, Val),
    at: Site,
    span: Span,
) -> Option<Op> {
    let position = elements.position(value, at).filter(|p| p.bounded)?;

    Some(Op::Borrow(Box::new(Borrow {
        cell: target,
        region: places.import(&elements.places, position.region),
        part: Part::Element(position.selector, elements.fixed_length(position.region)),
        span,
    })))
}

struct Builder<'a> {
    cx: &'a Cx<'a>,
    places: &'a mut Places,
    cells: &'a mut Cells,
    summaries: &'a Summaries,
    chains: &'a mut HashMap<(Span, usize), Vec<(Span, bool)>>,
    resolver: Resolver<'a>,
    resources: resources::Builder<'a>,
    elements: Facts<'a>,
    grown: HashMap<Span, usize>,
    /// The values loaded from a dynamic array's data, and the array.
    array_data: HashMap<usize, usize>,
    address_queries: HashSet<Span>,
    tasks: super::tasks::Builder,
}

impl Builder<'_> {
    fn operations(&mut self, event: &Event, at: Site) -> Vec<Op> {
        let mut ops = if matches!(
            event,
            Event::Call {
                expands: false,
                ..
            } | Event::IndirectCall {
                allocator: false,
                ..
            }
        ) {
            self.call(event, at)
        } else {
            self.memory(event, at)
        };

        if let Event::Field {
            base,
            base_ty,
            indirect: true,
            span,
            ..
        } = event
        {
            let cell = match base {
                LifetimeOperand::Value(v) => Some(self.cells.id(Cell::Value(*v))),
                LifetimeOperand::Place(p) => {
                    Some(self.cells.id(Cell::Place(self.places.place(*p, *base_ty))))
                }
                LifetimeOperand::Other => None,
            };

            if let Some(cell) = cell {
                ops.insert(
                    0,
                    Op::Read {
                        cell,
                        span: self.resources.member_read_span(*span),
                        members: None,
                    },
                );
            }
        }

        if let Event::Call {
            results,
            expands: false,
            ..
        }
        | Event::IndirectCall {
            results, ..
        } = event
        {
            // A new call overwrites its result slots even when no return-origin
            // contract is known. A returned argument is copied after the call.
            for &(index, value, ty) in results {
                if self
                    .resolver
                    .passthrough(event, index, &self.summaries.procs)
                    .is_some()
                {
                    continue;
                }

                if self.cx.compiler.ir_ty(ty).is_none() {
                    ops.push(Op::Replace(self.places.place(value, ty)));
                } else {
                    ops.push(Op::Define(self.cells.id(Cell::Value(value))));
                }
            }
        }

        ops.extend(
            self.tasks
                .operations(
                    self.cx,
                    event,
                    at,
                    &self.elements,
                    (self.places, self.cells),
                    &mut self.resolver,
                )
                .into_iter()
                .map(Op::Task),
        );
        let extra = self
            .resources
            .operations(event, self.places, self.cells, &mut self.resolver);

        if matches!(event, Event::Store { .. }) {
            ops.splice(0..0, extra);
        } else {
            for op in extra {
                self.release(op, &mut ops);
            }
        }

        // A result borrows the post-call storage; releases within the call precede it.
        // Passthrough results still copy the argument's (possibly dead) generation.
        ops.extend(self.returns(event, at));
        // A field the callee always leaves holding an argument holds it here too, once the
        // results have read what the field held before the call.
        // `@AddsToArray` already observes the stored value's escape; a second observation of the
        // same place would end the first one's retention.
        let observed = matches!(event, Event::Call { callee, .. }
            if callee.0 != u32::MAX && self.cx.compiler.proc_has_note(*callee, "AddsToArray"));

        for (dest, arg) in self.resolver.retained(event, &self.summaries.procs) {
            if let Some(id) = self.resolver.materialize_place(&dest)
                && let Some(source) = resources::operand_cell(self.cx, self.places, self.cells, arg)
            {
                let region = self.places.import(&self.resolver.places, id);

                // The escape observation precedes the copy it checks.
                if !observed {
                    ops.extend(self.resources.retention_escape(
                        self.places,
                        self.cells,
                        region,
                        (source, arg.span),
                    ));
                }

                ops.push(Op::Copy(vec![(self.cells.id(Cell::Place(region)), source)]));
            }
        }

        ops
    }

    /// Adds a resource operation of a call to `ops`, with what a release says of an array's data.
    fn release(&mut self, op: Op, ops: &mut Vec<Op>) {
        // Releasing a dynamic array's storage also releases what a later load of its data reads.
        let (mut before, mut after) = (None, None);
        let mut at = ops.len();

        if let Op::End(End {
            what,
            sure: true,
            span,
        }) = &op
        {
            match what {
                What::Owned {
                    region,
                    cells,
                    first,
                } => {
                    if self.places.types.get(region).is_some_and(|ty| {
                        self.cx.compiler.ir_ty(*ty).is_some()
                            && !self.cx.compiler.ty.types.is_pointer(*ty)
                    }) {
                        ops.push(Op::PointerLoad(cells[0], cells[0], *region, *span));
                        at += 1;
                    }

                    // A callee that frees a place and then stores a new value in it frees what
                    // the place held at entry: the release precedes the replacement. One that
                    // replaces first leaves the order as it is.
                    if *first
                        && let Some(replaced) = ops.iter().position(|o| {
                            matches!(o, Op::Replace(p) if self.places.contains(*p, *region)
                                || self.places.contains(*region, *p))
                        })
                    {
                        at = replaced;
                    }

                    if resizable(self.cx, self.places, *region) {
                        before = Some(release_data(self.places, self.cells, *region, *span));
                    }
                }
                What::Value(Release {
                    cell,
                    contents: false,
                    ..
                }) => {
                    after = (self.array_data.get(cell))
                        .map(|&region| release_data(self.places, self.cells, region, *span));
                }
                _ => {}
            }
        }

        ops.splice(
            at..at,
            (before.into_iter().flatten())
                .chain([op])
                .chain(after.into_iter().flatten()),
        );
    }

    fn memory(&mut self, event: &Event, at: Site) -> Vec<Op> {
        let Self {
            cx,
            places,
            cells,
            elements,
            grown,
            resources,
            tasks,
            array_data,
            ..
        } = self;
        let mut ops = selections(places, event);

        match *event {
            Event::Initialize {
                place,
                ty,
                ..
            } => {
                let p = places.place(place, ty);

                ops.push(Op::Replace(p));

                if resizable(cx, places, p) {
                    ops.push(Op::EmptyArray(p));
                }
            }
            Event::Branch {
                condition,
                span,
                then_block,
                else_block,
            } => ops.push(Op::Decision(
                span,
                then_block,
                else_block,
                tasks.completion(condition, elements, at),
                condition,
            )),
            Event::Iteration {
                region,
                ty,
                index,
                reverse,
                name,
                index_name,
                span,
                advance,
            } => {
                let region = places.place(region, ty);
                let index = places.place(index, TypeId::S64);

                ops.push(Op::Iteration {
                    region,
                    index,
                    reverse,
                    name,
                    index_name,
                    span,
                    advance,
                });
            }
            Event::ReadMemory {
                value,
                span,
            } => ops.push(Op::Use(cells.id(Cell::Value(value)), span)),
            Event::Use {
                place,
                ty,
                span,
            } => {
                let p = places.place(place, ty);

                if cx.compiler.ty.types.is_pointer(ty) {
                    if self.address_queries.contains(&span) {
                        return ops;
                    }

                    ops.push(Op::ObserveValue(cells.id(Cell::Place(p)), span));
                } else {
                    ops.push(Op::Use(cells.id(Cell::Place(p)), span));
                }
            }
            Event::Borrow {
                value,
                region,
                region_ty,
                span,
            } => {
                let r = places.place(region, region_ty);
                let target = cells.id(Cell::Value(value));

                if let Some(borrow) = element_borrow(places, elements, (target, value), at, span) {
                    ops.push(borrow);

                    if resizable(cx, places, r) {
                        ops.push(inherit_release(places, cells, r, target));
                    }
                } else if resizable(cx, places, r) {
                    ops.push(Op::Borrow(Box::new(Borrow {
                        cell: target,
                        region: r,
                        part: Part::Whole,
                        span,
                    })));
                    ops.push(inherit_release(places, cells, r, target));
                } else {
                    ops.push(Op::Copy(vec![(target, cells.id(Cell::Place(r)))]));
                }
            }
            Event::Load {
                place,
                value,
                ty,
                span,
            } => {
                let p = places.place(place, ty);
                let target = resources::value_cell(cx, places, cells, value, ty);

                if let Some(&(r, at)) = places.data.get(&p) {
                    if resizable(cx, places, r) {
                        ops.push(Op::Borrow(Box::new(Borrow {
                            cell: target,
                            region: r,
                            part: Part::Whole,
                            span: at,
                        })));
                        ops.push(inherit_release(places, cells, r, target));
                        array_data.insert(target, r);
                    } else {
                        ops.push(Op::Copy(vec![(target, cells.id(Cell::Place(r)))]));
                    }
                } else if cx.compiler.ty.types.is_pointer(ty)
                    || view(cx, ty)
                    || resources.resource_load(value)
                {
                    ops.push(Op::PointerLoad(target, cells.id(Cell::Place(p)), p, span));
                } else {
                    ops.push(Op::Copy(vec![(target, cells.id(Cell::Place(p)))]));
                }
            }
            Event::Store {
                place,
                value,
                ty,
                span,
                ..
            } => {
                let p = places.place(place, ty);

                ops.push(Op::IndexWrite(p));
                let ep = elements.place_of(place, ty);

                if let Some(parent) = elements.count_parent(ep) {
                    let region = places.import(&elements.places, parent);
                    let selector = elements.selector(value, Some(parent), at);

                    ops.push(Op::ends(
                        What::Elements(region, Box::new(Mutation::new(Action::Count, selector))),
                        span,
                    ));
                }

                let source = places.place(value, ty);

                if places.unresolved(p) && !resources.result_place(places.paths[p].0.0) {
                    ops.push(Op::Barrier);
                }

                ops.push(Op::Replace(p));

                if let Some(&r) = places.descriptor_fields.get(&p)
                    && !elements.is_count(ep)
                {
                    ops.push(Op::Replace(r));
                }

                let target = cells.id(Cell::Place(p));

                if cx.compiler.ty.types.is_pointer(ty) {
                    ops.push(Op::Copy(vec![(target, cells.id(Cell::Value(value)))]));
                } else {
                    let mut copies = vec![(target, cells.id(Cell::Place(source)))];

                    for (dst, src) in places.copied_fields(p, source) {
                        copies.push((cells.id(Cell::Place(dst)), cells.id(Cell::Place(src))));
                    }

                    ops.push(Op::Copy(copies));
                }

                if let Some(&(parent, _)) = places.data.get(&p)
                    && places.types.get(&parent).is_some_and(|&ty| view(cx, ty))
                {
                    ops.push(Op::Copy(vec![(
                        cells.id(Cell::Place(parent)),
                        cells.id(Cell::Value(value)),
                    )]));
                }
            }
            Event::Copy {
                value,
                source,
            } => ops.push(Op::Copy(vec![(
                cells.id(Cell::Value(value)),
                cells.id(Cell::Value(source)),
            )])),
            Event::Offset {
                value,
                source,
                span,
                ..
            } => {
                let target = cells.id(Cell::Value(value));

                ops.push(Op::Copy(vec![(target, cells.id(Cell::Value(source)))]));
                ops.push(Op::ForgetElement(target));

                if let Some(borrow) = element_borrow(places, elements, (target, value), at, span) {
                    ops.push(borrow);
                }
            }
            Event::View {
                value,
                source,
                from,
                to,
                span,
            } => {
                let source_cell = resources::value_cell(cx, places, cells, source, from);
                let source = places.place(source, from);
                let target = resources::value_cell(cx, places, cells, value, to);

                if super::super::lifetime_summary::borrows_view(cx.compiler, from, to) {
                    // The array borrows the elements without owning them: releasing it frees
                    // nothing of the source, and the source stays usable.
                    ops.push(Op::Define(target));
                } else if resizable(cx, places, source) {
                    ops.push(Op::Borrow(Box::new(Borrow {
                        cell: target,
                        region: source,
                        part: Part::Whole,
                        span,
                    })));
                } else {
                    ops.push(Op::Copy(vec![(target, source_cell)]));
                }

                let target_place = places.place(value, to);

                ops.push(Op::Copy(vec![(
                    cells.id(Cell::Place(target_place)),
                    target,
                )]));
            }
            Event::Grow {
                region,
                ty,
                span,
            } => {
                let r = places.place(region, ty);

                grown.insert(span, r);
                ops.push(Op::ends(What::Buffer(r), span));
            }
            Event::Barrier => ops.push(Op::Barrier),
            _ => {}
        }

        ops
    }

    fn call(&mut self, event: &Event, at: Site) -> Vec<Op> {
        let (args, _results, span, direct) = match event {
            Event::Call {
                callee,
                args,
                results,
                span,
                ..
            } => (args, results, *span, Some(*callee)),
            Event::IndirectCall {
                args,
                results,
                span,
                ..
            } => (args, results, *span, None),
            _ => return Vec::new(),
        };
        let Self {
            cx,
            places,
            resolver,
            summaries,
            elements,
            grown,
            chains,
            ..
        } = self;
        let mut ops = Vec::new();
        let strict = cx.lifetime_mode == jacket_config::LifetimeMode::Strict;

        for arg in resolver.read_arguments(event, &summaries.procs, !strict) {
            if let LifetimeOperand::Value(v) = arg.operand {
                ops.push(Op::Read {
                    cell: self.cells.id(Cell::Value(v)),
                    span: arg.span,
                    members: resolver.read_members(event, arg, &summaries.procs),
                });
            }
        }

        if direct.is_none() {
            ops.push(Op::Indirect(Box::new(resolver.call_targets(event)), span));
        }

        if direct.is_some_and(|callee| {
            crate::rules::lifetime_summary::swap::swaps_arguments(cx.compiler, callee)
        }) {
            let position = |formal| {
                args.iter()
                    .find(|a| a.formal == formal)
                    .and_then(|a| match a.operand {
                        LifetimeOperand::Value(v) | LifetimeOperand::Place(v) => {
                            elements.position(v, at)
                        }
                        LifetimeOperand::Other => None,
                    })
            };

            if let (Some(a), Some(b)) = (position(0), position(1))
                && a.region == b.region
                && a.bounded
                && b.bounded
            {
                let region = places.import(&elements.places, a.region);

                ops.push(Op::ends(
                    What::Elements(
                        region,
                        Box::new(Mutation {
                            action: Action::Swap,
                            first: a.selector,
                            second: b.selector,
                        }),
                    ),
                    span,
                ));
            }
        }

        // The chains name places in the compile as it is now.
        let effects = |guaranteed| {
            resolver
                .call_effects(event, &summaries.procs, guaranteed)
                .into_iter()
                .map(|(e, chain)| (e, SummarySite::spans(cx.compiler, &chain)))
                .collect::<Vec<_>>()
        };
        let guaranteed = effects(true);
        let mut may = effects(false);

        may.extend(
            resolver
                .unknown_effects(event, &summaries.procs)
                .into_iter()
                .map(|e| (e, vec![(span, false)])),
        );

        for (effect, chain) in may {
            if cx.lifetime_mode == jacket_config::LifetimeMode::Strict
                && !guaranteed.iter().any(|(e, _)| e == &effect)
                && let Some(id) = resolver.materialize(&effect.target)
            {
                let region = places.import(&resolver.places, id);

                match effect.kind {
                    Kind::Resize => ops.push(Op::may_end(What::Buffer(region), span)),
                    Kind::Unknown => ops.push(Op::may_end(What::Reachable(region), span)),
                    Kind::Mutation(mut m) => {
                        let p = elements.places.lookup(places, region);
                        let resolve = |s| {
                            if let Selector::Local(v) = s {
                                elements.selector(v, p, at)
                            } else {
                                s
                            }
                        };

                        m.first = resolve(m.first);
                        m.second = resolve(m.second);
                        ops.push(Op::may_end(What::Elements(region, Box::new(m)), span));
                    }
                    _ => {}
                }

                keep_shortest(chains, (span, region), chain);
            }

            if let Kind::Mutation(mutation) = effect.kind
                && effect.guard.is_none()
                && let Some(id) = resolver.materialize(&effect.target)
            {
                let region = places.import(&resolver.places, id);

                ops.push(Op::IterationMutation(region, Box::new(mutation), span));
            }

            if effect.kind != Kind::Write {
                continue;
            }

            if let Some(id) = resolver.materialize(&effect.target) {
                let p = places.import(&resolver.places, id);

                ops.push(Op::Replace(
                    places.data.get(&p).map_or(p, |(owner, _)| *owner),
                ));
            }
        }

        for (effect, chain) in guaranteed {
            if let Kind::Mutation(mut mutation) = effect.kind
                && effect.guard.is_none()
                && let Some(id) = resolver.materialize(&effect.target)
            {
                let region = places.import(&resolver.places, id);
                let local_region = elements.places.lookup(places, region);
                let resolve = |s| match s {
                    Selector::Local(v) => elements.selector(v, local_region, at),
                    other => other,
                };

                mutation.first = resolve(mutation.first);
                mutation.second = resolve(mutation.second);
                ops.push(Op::ends(What::Elements(region, Box::new(mutation)), span));
                keep_shortest(chains, (span, region), chain.clone());
            }

            if effect.kind != Kind::Resize || effect.guard.is_some() {
                continue;
            }

            if let Some(id) = resolver.materialize(&effect.target) {
                let r = places.import(&resolver.places, id);

                if grown.get(&span) != Some(&r) {
                    ops.push(Op::ends(What::Buffer(r), span));
                    keep_shortest(chains, (span, r), chain);
                }
            }
        }

        if resolver.call_stops(event, &summaries.procs) {
            ops.push(Op::Stop);
        }

        ops
    }

    fn returns(&mut self, event: &Event, at: Site) -> Vec<Op> {
        let (results, span) = match event {
            Event::Call {
                results,
                span,
                expands: false,
                ..
            }
            | Event::IndirectCall {
                results,
                span,
                ..
            } => (results, *span),
            _ => return Vec::new(),
        };
        let Self {
            cx,
            places,
            cells,
            resolver,
            summaries,
            elements,
            ..
        } = self;
        let mut resized = HashSet::default();

        for (e, _) in resolver.call_effects(event, &summaries.procs, false) {
            if e.kind == Kind::Resize
                && let Some(p) = resolver.materialize(&e.target)
            {
                resized.insert(places.import(&resolver.places, p));
            }
        }

        let allocator_resize = matches!(event, Event::IndirectCall { allocator: true, args, .. } if args.first().and_then(|a| a.constant) == Some(1));
        let mut ops = Vec::new();

        for &(index, value, ty) in results {
            // A memory-class POD result owns its copied bytes, including when
            // the callee copied an array element into the return slot.
            if cx.compiler.ty.types.as_struct(ty).is_some()
                && resolver.storage_fields(ty, 0).is_empty()
            {
                continue;
            }

            let target = resources::value_cell(cx, places, cells, value, ty);

            if let Some(arg) = resolver.passthrough(event, index, &summaries.procs) {
                if let Some(source) = resources::operand_cell(cx, places, cells, &arg) {
                    ops.push(Op::Copy(vec![(target, source)]));

                    if !cx.compiler.ty.types.is_pointer(arg.ty)
                        || resolver.adjusted_result(event, index, &summaries.procs)
                    {
                        ops.push(Op::ForgetElement(target));
                    }
                }
            } else if let Some(path) = resolver.value(value, &summaries.procs)
                && let Some(p) = resolver.materialize(&path)
            {
                let region = places.import(&resolver.places, p);

                if cx.compiler.ty.types.is_pointer(ty)
                    && places
                        .types
                        .get(&region)
                        .is_some_and(|&t| cx.compiler.ty.types.is_pointer(t))
                    && !allocator_resize
                    && !resized.contains(&region)
                {
                    ops.push(Op::PointerLoad(
                        target,
                        cells.id(Cell::Place(region)),
                        region,
                        span,
                    ));
                } else {
                    ops.push(Op::Borrow(Box::new(Borrow {
                        cell: target,
                        region,
                        part: Part::Whole,
                        span,
                    })));
                }
            }

            if let Some((path, key)) = resolver.element(value, &summaries.procs)
                && let Some(id) = resolver.materialize(&path)
            {
                let region = places.import(&resolver.places, id);
                let key = match key {
                    Selector::Local(v) => elements.selector(v, None, at),
                    Selector::Result(index) => results
                        .iter()
                        .find(|(n, ..)| *n == index)
                        .map_or(Selector::Unknown, |(_, v, _)| {
                            elements.selector(*v, None, at)
                        }),
                    other => other,
                };

                ops.push(Op::Borrow(Box::new(Borrow {
                    cell: target,
                    region,
                    part: Part::Entry(key),
                    span,
                })));
            }
        }

        ops
    }
}

fn address_queries(cx: &Cx, body: &LifetimeBody, summaries: &Summaries) -> HashSet<Span> {
    let mut spans = HashSet::default();

    for event in body.blocks.iter().flat_map(|b| &b.events) {
        match event {
            Event::Call {
                callee,
                args,
                ..
            } => {
                let direct =
                    crate::rules::lifetime_summary::address_query(cx.compiler, *callee, args);

                spans.extend(
                    args.iter()
                        .filter(|a| {
                            direct && a.formal == 3
                                || summaries
                                    .procs
                                    .get(callee)
                                    .is_some_and(|s| s.address_queries.contains(&a.formal))
                        })
                        .map(|a| a.span),
                );
            }
            Event::IndirectCall {
                args,
                allocator: true,
                ..
            } if args.iter().find(|a| a.formal == 0).and_then(|a| a.constant) == Some(9) => {
                spans.extend(args.iter().filter(|a| a.formal == 3).map(|a| a.span));
            }
            _ => {}
        }
    }

    spans
}

/// Records `chain` as the explanation of the effect at `key`, unless one that is shorter, or
/// equal in length and earlier in the source, is already recorded. A call has several effects on
/// one region, found in no fixed order; the explanation must not depend on which came first.
fn keep_shortest(
    chains: &mut HashMap<(Span, usize), Vec<(Span, bool)>>,
    key: (Span, usize),
    chain: Vec<(Span, bool)>,
) {
    let rank = |c: &[(Span, bool)]| {
        (
            c.len(),
            c.iter().map(|&(s, call)| (s, call)).collect::<Vec<_>>(),
        )
    };

    match chains.get(&key) {
        Some(old) if rank(old) <= rank(&chain) => {}
        _ => {
            chains.insert(key, chain);
        }
    }
}

/// The elements this event lets be other ones: a write to what a subscript reads, a loop's
/// next element, or a subscript that follows no variable and is evaluated again.
fn selections(places: &mut Places, event: &Event) -> Vec<Op> {
    let selected = match *event {
        Event::Store {
            place, ..
        }
        | Event::Initialize {
            place, ..
        } => places.selected_by(place),
        Event::Iteration {
            index, ..
        } => places.selected_by(index),
        Event::Address {
            place,
            ty,
            ..
        } => {
            let base = places.place(place, ty);

            places.selected_within(base)
        }
        Event::IteratorCopy {
            place,
            ty,
        } => {
            let copy = places.place(place, ty);
            let elements = places.selected_by(place);

            return std::iter::once(copy)
                .chain(elements.iter().copied())
                .map(Op::Select)
                .collect();
        }
        Event::Index {
            result,
            result_ty,
            index: None,
            ..
        } if !places.follows_variable(result) => {
            return vec![Op::Select(places.place(result, result_ty))];
        }
        _ => &[],
    };

    selected
        .iter()
        .map(|&element| Op::Select(element))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: u32) -> Span {
        Span {
            file: jaic::source::FileId::default(),
            start,
            end: start + 1,
        }
    }

    /// The effects of a call arrive in no fixed order; the chain kept is the same either way.
    #[test]
    fn the_shortest_chain_is_kept_whatever_the_order() {
        let key = (at(0), 0);
        let direct = vec![(at(0), false)];
        let through = vec![(at(0), false), (at(5), true), (at(9), true)];
        let mut first = HashMap::default();
        let mut second = HashMap::default();

        keep_shortest(&mut first, key, direct.clone());
        keep_shortest(&mut first, key, through.clone());
        keep_shortest(&mut second, key, through);
        keep_shortest(&mut second, key, direct.clone());

        assert_eq!(first[&key], direct);
        assert_eq!(second[&key], direct);
    }
}
