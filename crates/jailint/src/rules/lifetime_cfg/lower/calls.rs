//! What a call does: it reads through its arguments, ends and replaces what its callees'
//! summaries say, and gives new results.
use super::{
    Action, End, Event, HashSet, Kind, LifetimeArgument, LifetimeOperand, Lower, Mutation, Op,
    Origin, Part, ProcId, Release, Selector, Site, Span, TypeId, TypeKind, Val, What, Who,
    resizable,
};
use crate::rules::lifetime_summary::{
    Effect, Path, Root, Site as SummarySite, swap::swaps_arguments,
};

/// The callee of an indirect call.
pub(super) const UNKNOWN: ProcId = ProcId(u32::MAX);

/// What an allocator is asked to do (`Allocator_Mode`).
const ALLOCATE: u64 = 0;
const RESIZE: u64 = 1;
const FREE: u64 = 2;

pub(super) struct Call<'e> {
    pub(super) event: &'e Event,
    pub(super) callee: ProcId,
    pub(super) args: &'e [LifetimeArgument],
    pub(super) span: Span,
    at: Site,
    /// The `Allocator_Mode` of a call to an allocator, where it is a constant.
    mode: Option<u64>,
}

impl Lower<'_> {
    pub(super) fn call(&mut self, event: &Event, at: Site) {
        let (callee, args, results, span, expands, allocator) = match event {
            Event::Call {
                callee,
                args,
                results,
                span,
                expands,
                ..
            } => (*callee, args, results, *span, *expands, false),
            Event::IndirectCall {
                args,
                results,
                span,
                allocator,
                ..
            } => (UNKNOWN, args, results, *span, false, *allocator),
            _ => return,
        };
        let call = Call {
            event,
            callee,
            args,
            span,
            at,
            mode: (args.first().filter(|_| allocator)).and_then(|a| a.constant),
        };

        // A macro's own events are in this body, where it is expanded.
        let (ended, started): (Vec<_>, Vec<_>) = (self.tasks)
            .operations(
                self.cx,
                event,
                at,
                &self.elements,
                (self.places, self.cells),
                &mut self.resolver,
            )
            .into_iter()
            .partition(|op| op.borrowed().is_empty());

        self.ops.extend(ended.into_iter().map(Op::Task));

        if expands {
            self.ops.extend(started.into_iter().map(Op::Task));
            return;
        }

        let mut resized = HashSet::default();

        if !allocator {
            self.argument_reads(&call);
            self.swap(&call);
            resized = self.effects(&call);
        } else if call.mode == Some(FREE)
            && let Some(cell) = self.argument(args, 3)
        {
            self.end(Release::whole(cell, UNKNOWN), true, span);
        }

        self.ops.extend(started.into_iter().map(Op::Task));

        if self.resolver.call_stops(event, &self.summaries.procs) {
            self.ops.push(Op::Stop);
            return;
        }

        for &result in results {
            self.result(&call, result, &resized);
            self.entry(&call, result, results);
        }

        self.call_escapes(&call);
    }

    fn argument_reads(&mut self, call: &Call<'_>) {
        let procs = &self.summaries.procs;

        for arg in self
            .resolver
            .read_arguments(call.event, procs, !self.strict())
        {
            if let LifetimeOperand::Value(v) = arg.operand {
                let members = self.resolver.read_members(call.event, arg, procs);
                let cell = self.scalar(v);

                self.ops.push(Op::Read {
                    cell,
                    span: arg.span,
                    members,
                });
            }
        }

        if call.callee == UNKNOWN {
            let targets = self.resolver.call_targets(call.event);

            self.ops.push(Op::Indirect(Box::new(targets), call.span));
        }
    }

    /// A call that exchanges two elements of one array.
    fn swap(&mut self, call: &Call<'_>) {
        if call.callee == UNKNOWN || !swaps_arguments(self.cx.compiler, call.callee) {
            return;
        }

        let position = |formal| match call.args.iter().find(|a| a.formal == formal)?.operand {
            LifetimeOperand::Value(v) | LifetimeOperand::Place(v) => {
                (self.elements.position(v, call.at)).filter(|p| p.bounded)
            }
            LifetimeOperand::Other => None,
        };

        if let (Some(a), Some(b)) = (position(0), position(1))
            && a.region == b.region
        {
            let region = self.places.import(&self.elements.places, a.region);
            let swap = Mutation {
                action: Action::Swap,
                first: a.selector,
                second: b.selector,
            };

            self.end(What::Elements(region, Box::new(swap)), true, call.span);
        }
    }

    /// Ends and replaces what the summaries of the callees say, and returns the places whose
    /// storage may be allocated again. An end that is only possible counts in strict mode.
    ///
    /// What a call ends through its arguments comes first, then what it only may end, so that no
    /// end finds a value that the same call has ended. A summary seldom says whether a sure end
    /// of a place comes before or after a write there. After it, the end takes no pointer into
    /// the storage the place held before, so that is where it goes unless the summary knows.
    fn effects(&mut self, call: &Call<'_>) -> HashSet<usize> {
        let procs = &self.summaries.procs;
        let strict = self.strict();
        let sure = self.resolver.call_effects(call.event, procs, true);
        let known: HashSet<Effect> = sure.iter().map(|(e, _)| e.clone()).collect();
        let possible = self.resolver.call_effects(call.event, procs, false);
        let unknown = self.resolver.unknown_effects(call.event, procs);
        let mut resized = HashSet::default();
        let mut replaced = Vec::new();
        let mut before = self.ended_arguments(call);
        let mut after = Vec::new();

        if strict && !unknown.is_empty() {
            // It may release what an argument points at, even where no place names that.
            for arg in call.args {
                if self.cx.compiler.ty.types.is_pointer(arg.ty)
                    && let Some(cell) = self.operand(arg.operand, arg.ty)
                {
                    before.push((Release::whole(cell, call.callee), false));
                }
            }
        }

        let effects = (sure.into_iter())
            .map(|(e, chain)| (e.guard.is_none(), e, chain))
            .chain(
                (possible.into_iter())
                    .filter(|(e, _)| !known.contains(e))
                    .chain(unknown.into_iter().map(|e| (e, Vec::new())))
                    .map(|(e, chain)| (false, e, chain)),
            );

        for (sure, effect, chain) in effects {
            if effect.kind == Kind::Write {
                if let Some(p) = self.target(&effect.target) {
                    let owner = self.places.data.get(&p).map_or(p, |(owner, _)| *owner);

                    replaced.push(Op::Replace(owner));
                }

                continue;
            }

            if let Kind::Mutation(mutation) = effect.kind
                && effect.guard.is_none()
                && let Some(region) = self.target(&effect.target)
            {
                self.ops
                    .push(Op::IterationMutation(region, Box::new(mutation), call.span));
            }

            if effect.kind == Kind::Resize {
                resized.extend(self.target(&effect.target));
            }

            if !sure && !strict {
                continue;
            }

            for what in self.ended(call, &effect) {
                if let What::Buffer(region) | What::Reachable(region) | What::Elements(region, _) =
                    what
                {
                    self.explain(call.span, region, &chain);
                }

                let first = if sure {
                    self.frees_first(call, &effect)
                } else {
                    what.who() == Who::Moved
                };

                if first {
                    before.push((what, sure));
                } else {
                    after.push((what, sure));
                }
            }
        }

        for (what, sure) in before {
            self.end(what, sure, call.span);
        }

        self.ops.append(&mut replaced);

        for (what, sure) in after {
            self.end(what, sure, call.span);
        }

        resized
    }

    /// What a call ends through an argument itself, whatever that names here: what a pointer or
    /// a handle refers to, what it owns, and temporary storage since a watermark.
    fn ended_arguments(&mut self, call: &Call<'_>) -> Vec<(What, bool)> {
        let procs = &self.summaries.procs;
        let (mut sure, mut possible) = (Vec::new(), Vec::new());

        for kind in [Kind::RestoreTemporary, Kind::Free] {
            let formals = |sure| self.resolver.ended_formals(call.event, procs, kind, sure);
            let (certain, any) = (formals(true), formals(false));

            for arg in call.args.iter().filter(|a| any.contains(&a.formal)) {
                let Some(cell) = self.operand(arg.operand, arg.ty) else {
                    continue;
                };
                let what = if kind == Kind::Free {
                    Release::whole(cell, call.callee)
                } else {
                    What::Since(cell)
                };

                if certain.contains(&arg.formal) {
                    sure.push((what, true));
                } else if self.strict() {
                    possible.push((what, false));
                }
            }
        }

        // A body that frees what an argument owns, and does not give those places a new value,
        // leaves the argument holding released storage.
        for (formal, contents) in
            (procs.get(call.callee).into_iter()).flat_map(|s| s.released_contents_all())
        {
            let struct_pointer = |ty| {
                let types = &self.cx.compiler.ty.types;

                types.pointee(ty).is_some_and(|ty| {
                    matches!(types.kind(types.repr_struct(ty)), TypeKind::Struct(_))
                })
            };

            if !contents.reset
                && let Some(arg) = call.args.iter().find(|a| a.formal == formal)
                && struct_pointer(arg.ty)
                && let Some(cell) = self.operand(arg.operand, arg.ty)
                && !(sure.iter()).any(|(what, _)| what.cells().contains(&cell))
            {
                let release = Release {
                    cell,
                    callee: call.callee,
                    contents: true,
                    fields: contents.fields,
                    data: false,
                };

                sure.push((What::Value(release), true));
            }
        }

        sure.append(&mut possible);
        sure
    }

    /// Whether the callee frees what a place held and then gives it a new value.
    fn frees_first(&self, call: &Call<'_>, effect: &Effect) -> bool {
        effect.kind == Kind::Free
            && self.summaries.procs.get(call.callee).is_some_and(|s| {
                s.free_then_write.iter().any(|(freed, _)| {
                    !freed.steps.is_empty() && effect.target.steps.ends_with(&freed.steps)
                })
            })
    }

    /// The table: what each kind of effect of a call ends.
    fn ended(&mut self, call: &Call<'_>, effect: &Effect) -> Vec<What> {
        let what = match effect.kind {
            Kind::Resize => (self.target(&effect.target))
                // `Event::Grow` says so already.
                .filter(|region| self.grown.get(&call.span) != Some(region))
                .map(What::Buffer),
            Kind::Mutation(mut mutation) => self.target(&effect.target).map(|region| {
                let array = self.elements.places.lookup(self.places, region);

                for selector in [&mut mutation.first, &mut mutation.second] {
                    if let Selector::Local(v) = *selector {
                        *selector = self.elements.selector(v, array, call.at);
                    }
                }

                What::Elements(region, Box::new(mutation))
            }),
            Kind::Free => self.storage(&effect.target).map(|region| What::Owned {
                region,
                cells: vec![self.held(region)],
            }),
            Kind::Unknown => {
                let reached = self.target(&effect.target).map(What::Reachable);
                let owned = self.storage(&effect.target).map(|region| {
                    let mut under = self.places.descendants(region);

                    under.push(region);

                    What::Owned {
                        region,
                        cells: under.into_iter().map(|p| self.held(p)).collect(),
                    }
                });

                return reached.into_iter().chain(owned).collect();
            }
            Kind::Advance => match effect.target.root {
                Root::Until(proc) => Some(What::Until(proc)),
                _ => None,
            },
            Kind::ResetTemporary => Some(What::Temporary),
            Kind::RestoreTemporary => {
                (self.storage(&effect.target)).map(|p| What::Since(self.held(p)))
            }
            Kind::Write | Kind::StoreTemporary | Kind::Retain(_) => None,
        };

        what.into_iter().collect()
    }

    /// Storage ends here. Where it was a dynamic array's, the array's data pointer dangles from
    /// now on.
    fn end(&mut self, what: What, sure: bool, span: Span) {
        let array = match &what {
            What::Owned {
                region, ..
            } => {
                let region = *region;
                let compiler = self.cx.compiler;

                // A handle is followed from its release on, since nothing else says it is one.
                if sure
                    && (self.places.types.get(&region)).is_some_and(|&ty| {
                        compiler.ir_ty(ty).is_some() && !compiler.ty.types.is_pointer(ty)
                    })
                {
                    let cell = self.held(region);

                    self.ops.push(Op::PointerLoad(cell, cell, region, span));
                }

                resizable(self.cx, self.places, region).then_some(region)
            }
            What::Value(release) if !release.contents => {
                self.array_data.get(&release.cell).copied()
            }
            _ => None,
        };

        self.ops.push(Op::End(End {
            what,
            sure,
            span,
        }));

        if sure && let Some(array) = array {
            let cell = self.data_cell(array);

            self.seed(cell, Origin::Released, span);
            self.ops.push(Op::ends(
                What::Value(Release {
                    cell,
                    callee: UNKNOWN,
                    contents: false,
                    fields: None,
                    data: true,
                }),
                span,
            ));
        }
    }

    /// The place `path` names, or the array or string whose elements it is among.
    fn target(&mut self, path: &Path) -> Option<usize> {
        let p = self.resolver.materialize(path)?;

        Some(self.places.import(&self.resolver.places, p))
    }

    /// The place that owns the storage `path` names.
    fn storage(&mut self, path: &Path) -> Option<usize> {
        let p = self.resolver.materialize_storage(path)?;

        Some(self.places.import(&self.resolver.places, p))
    }

    /// Records `chain` as how the call at `span` comes to move the storage of `region`, unless
    /// one that is shorter, or as long and earlier in the source, is already recorded: a call
    /// has several effects on one region, found in no fixed order.
    fn explain(&mut self, span: Span, region: usize, chain: &[SummarySite]) {
        // The chain names places in the compile as it is now.
        let mut chain = SummarySite::spans(self.cx.compiler, chain);

        if chain.is_empty() {
            chain.push((span, false));
        }

        self.chains
            .entry((span, region))
            .and_modify(|old| {
                if (chain.len(), &chain) < (old.len(), old) {
                    old.clone_from(&chain);
                }
            })
            .or_insert(chain);
    }

    /// A call gives each of its results a new value, or one of its arguments again.
    fn result(
        &mut self,
        call: &Call<'_>,
        (index, value, ty): (usize, Val, TypeId),
        resized: &HashSet<usize>,
    ) {
        let types = &self.cx.compiler.ty.types;
        let procs = &self.summaries.procs;
        let cell = self.value(value, ty);
        // A memory-class result that refers to no storage owns its copied bytes, including when
        // the callee copied an array element into the return slot.
        let plain = types.as_struct(ty).is_some() && self.resolver.storage_fields(ty, 0).is_empty();

        if !plain && let Some(arg) = self.resolver.passthrough(call.event, index, procs) {
            if let Some(source) = self.operand(arg.operand, arg.ty) {
                self.ops.push(Op::Copy(vec![(cell, source)]));

                if !types.is_pointer(arg.ty)
                    || self.resolver.adjusted_result(call.event, index, procs)
                {
                    self.ops.push(Op::ForgetElement(cell));
                }
            }

            return;
        }

        if self.cx.compiler.ir_ty(ty).is_none() {
            let p = self.places.place(value, ty);

            self.ops.push(Op::Replace(p));
        } else {
            self.ops.push(Op::Define(cell));
        }

        if plain {
            return;
        }

        self.result_fields(call, value, ty);

        let path = self.resolver.value(value, procs);
        let root = path.as_ref().map(|p| &p.root);
        let origin = match root {
            Some(Root::Heap | Root::CallerAllocator) => Some(Origin::Heap),
            Some(Root::Temporary) => Some(Origin::Temporary),
            Some(Root::Until(p)) => Some(Origin::Until(*p)),
            None if call.mode == Some(ALLOCATE) => Some(Origin::Heap),
            _ => None,
        };
        let may_be_temporary =
            (procs.get(call.callee)).is_some_and(|s| s.may_returns.contains(&index));

        match origin {
            Some(Origin::Heap) | None if may_be_temporary => self.ops.push(Op::Seed {
                possible: true,
                cell,
                origin: Origin::Temporary,
                span: call.span,
            }),
            Some(origin) => self.seed(cell, origin, call.span),
            None => {}
        }

        if root == Some(&Root::Watermark) {
            self.ops.push(Op::Mark(cell));
        }

        if let Some(region) = path.and_then(|path| self.target(&path)) {
            let is_pointer = |ty| self.cx.compiler.ty.types.is_pointer(ty);

            // The callee returns what a place holds, unless it is where the storage it
            // allocated again went.
            if is_pointer(ty)
                && self
                    .places
                    .types
                    .get(&region)
                    .is_some_and(|&t| is_pointer(t))
                && call.mode != Some(RESIZE)
                && !resized.contains(&region)
            {
                let held = self.held(region);

                self.ops
                    .push(Op::PointerLoad(cell, held, region, call.span));
            } else {
                self.borrow(cell, region, Part::Whole, call.span);
            }
        }
    }

    /// The members of a result that the callee gives new storage.
    fn result_fields(&mut self, call: &Call<'_>, value: Val, ty: TypeId) {
        let procs = &self.summaries.procs;

        if (procs.get(call.callee))
            .is_none_or(|s| s.return_fields.is_empty() && s.may_return_fields.is_empty())
        {
            return;
        }

        for projections in self.resolver.storage_fields(ty, 0) {
            let root = self
                .resolver
                .field_origin(value, ty, &projections, procs, 0)
                .map(|p| p.root);
            let sure = root == Some(Root::Temporary);
            let origin = if self
                .resolver
                .field_may_temporary(value, ty, &projections, procs, 0)
            {
                Origin::Temporary
            } else if matches!(root, Some(Root::Heap | Root::CallerAllocator)) {
                Origin::Heap
            } else {
                continue;
            };
            let place = self.places.place(value, ty);
            let field = projections
                .into_iter()
                .fold(place, |p, projection| self.places.project(p, projection));
            let cell = self.held(field);

            self.ops.push(Op::Seed {
                possible: matches!(origin, Origin::Temporary) && !sure,
                cell,
                origin,
                span: call.span,
            });
        }
    }

    /// A result that points at an entry of a container, by its key or index.
    fn entry(
        &mut self,
        call: &Call<'_>,
        (_, value, ty): (usize, Val, TypeId),
        results: &[(usize, Val, TypeId)],
    ) {
        let Some((path, key)) = self.resolver.element(value, &self.summaries.procs) else {
            return;
        };
        let Some(region) = self.target(&path) else {
            return;
        };
        let key = match key {
            Selector::Local(v) => self.elements.selector(v, None, call.at),
            Selector::Result(index) => results
                .iter()
                .find(|(n, ..)| *n == index)
                .map_or(Selector::Unknown, |&(_, v, _)| {
                    self.elements.selector(v, None, call.at)
                }),
            other => other,
        };
        let cell = self.value(value, ty);

        self.borrow(cell, region, Part::Entry(key), call.span);
    }
}
