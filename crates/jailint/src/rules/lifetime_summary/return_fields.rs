//! An aggregate's storage fields can have different return origins.
use super::{
    Def, Event, HashMap, HashSet, LifetimeArgument, Path, Procs, Projection, Resolver, Root,
    Selector, Step, Summary, TypeId, TypeKind, Val, value,
};
use crate::rules::lifetime_summary::Seen;

impl super::prepared::Core<'_> {
    pub(super) fn finish_definition_index(
        &mut self,
        body: &super::LifetimeBody,
        places: &super::Places,
    ) {
        let stack: HashSet<_> = body.stack_places.iter().copied().collect();

        for (id, ((value, _), path)) in places.paths.iter().enumerate() {
            if path.is_empty() && stack.contains(value) {
                self.owned.insert(id);
            }
        }

        self.write_sources = self
            .writes
            .iter()
            .filter_map(|(&p, values)| {
                let first = *values.first()?;
                values.iter().all(|v| *v == first).then_some((p, first))
            })
            .collect();
        self.load_sources = ordered_load_sources(body, places, &self.write_sources, &self.owned);
        let empty_descriptors: HashMap<_, _> = body
            .blocks
            .iter()
            .flat_map(|b| &b.events)
            .filter_map(|e| match e {
                Event::EmptyDescriptor {
                    value,
                    ty,
                } => Some((*value, *ty)),
                _ => None,
            })
            .collect();

        self.empty_values = empty_descriptors
            .iter()
            .filter(|&(&source, &ty)| {
                places.existing(source, ty).is_none_or(|p| {
                    !self.exposed.contains(&places.root_of(p))
                        && !self.writes.contains_key(&p)
                        && !places
                            .descendants(p)
                            .iter()
                            .any(|p| self.writes.contains_key(p))
                })
            })
            .map(|(&source, _)| source)
            .collect();
        self.nullable_sources = self
            .writes
            .iter()
            .filter_map(|(&place, sources)| {
                if self.write_sources.contains_key(&place) {
                    return None;
                }

                let mut selected = None;

                for &source in sources {
                    if self.empty_values.contains(&source) {
                        continue;
                    }

                    if selected.is_some_and(|old| old != source) {
                        return None;
                    }

                    selected = Some(source);
                }

                selected.map(|source| (place, source))
            })
            .collect();
    }
}

impl Resolver<'_> {
    pub(in crate::rules) fn storage_fields(
        &self,
        ty: TypeId,
        depth: usize,
    ) -> Vec<Vec<Projection>> {
        if depth > super::MAX_PATH {
            return Vec::new();
        }

        let Some(st) = self.compiler.ty.types.as_struct(ty) else {
            return Vec::new();
        };
        let mut out = Vec::new();

        for field in self.compiler.ty.types.struct_info(st).fields.iter() {
            let Some(name) = field.name else {
                continue;
            };
            let head = Projection::Field(name);

            if self.compiler.ty.types.as_struct(field.ty).is_some() {
                for path in self.storage_fields(field.ty, depth + 1) {
                    out.push(std::iter::once(head).chain(path).collect());
                }
            } else if self.compiler.ir_ty(field.ty).is_none()
                || self.compiler.ty.types.is_pointer(field.ty)
            {
                out.push(vec![head]);
            }
        }

        out
    }

    fn return_definitions(&self) -> &(HashSet<usize>, HashSet<usize>) {
        self.return_definitions.get_or_init(|| {
            let doms = super::flow::return_dominators(self.body);
            let mut writes = HashSet::default();
            let mut initialized = HashSet::default();

            for event in self
                .body
                .blocks
                .iter()
                .enumerate()
                .filter(|(i, _)| doms[*i])
                .flat_map(|(_, b)| &b.events)
            {
                match event {
                    Event::Store {
                        place,
                        ty,
                        ..
                    } => {
                        if let Some(p) = self.places.existing(*place, *ty) {
                            writes.insert(p);
                        }
                    }
                    Event::Initialize {
                        place,
                        ty,
                        ..
                    } => {
                        if let Some(p) = self.places.existing(*place, *ty) {
                            initialized.insert(p);
                        }
                    }
                    _ => {}
                }
            }

            (writes, initialized)
        })
    }

    fn return_definition(&self, place: usize) -> bool {
        if self.return_definitions().0.contains(&place) {
            return true;
        }

        if let Some(&proven) = self.return_cuts.borrow().get(&place) {
            return proven;
        }

        let mut queue = std::collections::VecDeque::from([0]);
        let mut seen = vec![false; self.body.blocks.len()];
        let mut proven = true;

        while let Some(i) = queue.pop_front() {
            if std::mem::replace(&mut seen[i], true) {
                continue;
            }

            let b = &self.body.blocks[i];

            if b.events.iter().any(|e| matches!(e, Event::Store{place:p,ty,..} if self.places.existing(*p,*ty) == Some(place))) {continue;}

            if b.normal_return {
                proven = false;
                break;
            }

            queue.extend(&b.successors);
        }

        self.return_cuts.borrow_mut().insert(place, proven);
        proven
    }

    // Empty defaults carry no storage. Conditional definitions may still describe
    // every nonempty result, as with a nullable allocation or a default error record.
    fn empty_field_default(&self, place: usize, projections: &[Projection]) -> bool {
        if !self.return_definitions().1.contains(&place)
            || self.exposed.contains(&self.places.root_of(place))
        {
            return false;
        }

        let mut ty = self.places.paths[place].0.1;
        let Some(image) = self.compiler.ty.default_images.get(&ty) else {
            return false;
        };
        let mut offset = 0u64;

        for projection in projections {
            let Projection::Field(name) = projection else {
                return false;
            };
            let Some(st) = self.compiler.ty.types.as_struct(ty) else {
                return false;
            };
            let Some(field) = self
                .compiler
                .ty
                .types
                .struct_info(st)
                .fields
                .iter()
                .find(|f| f.name == Some(*name))
            else {
                return false;
            };

            offset += field.offset;
            ty = field.ty;
        }

        let Some(image) = image else {
            return true;
        };
        let end = offset + self.compiler.ty.types.size_of(ty);

        image
            .bytes
            .get(offset as usize..end as usize)
            .is_some_and(|b| b.iter().all(|&v| v == 0))
            && !image
                .relocs
                .iter()
                .any(|r| r.offset >= offset && r.offset < end)
    }

    // Null descriptors contribute no storage to a return-origin join. Only fresh
    // constants with no writes or exposed address can be discarded this way.
    pub(super) fn return_source(&self, place: usize) -> Option<Val> {
        if let Some(&source) = self.write_sources.get(&place) {
            return Some(source);
        }

        if !self.return_mode.get() {
            return None;
        }

        self.nullable_sources.get(&place).copied()
    }

    pub(super) fn returned_field_origin(
        &self,
        value: Val,
        ty: TypeId,
        projections: &[Projection],
        all: &Procs,
        depth: usize,
    ) -> Option<Path> {
        if depth > 24 {
            return None;
        }

        for def in self.values.get(&value).into_iter().flatten() {
            match def {
                Def::Call(..) => return self.field_origin(value, ty, projections, all, depth + 1),
                Def::Copy(source) if *source != value => {
                    return self.returned_field_origin(*source, ty, projections, all, depth + 1);
                }
                _ => {}
            }
        }

        let root = self.places.existing(value, ty)?;

        if let Some(source) = self.return_source(root)
            && source != value
            && (self.return_definition(root) || self.empty_field_default(root, projections))
        {
            return self.returned_field_origin(source, ty, projections, all, depth + 1);
        }

        None
    }

    pub(in crate::rules) fn field_origin(
        &self,
        value: Val,
        ty: TypeId,
        projections: &[Projection],
        all: &Procs,
        depth: usize,
    ) -> Option<Path> {
        let key = (value, ty, projections.to_vec());

        if let Some(path) = self.field_origins.borrow().get(&key).cloned() {
            return Some(path);
        }

        let path = self.compute_field_origin(value, ty, projections, all, depth)?;

        self.field_origins.borrow_mut().insert(key, path.clone());
        Some(path)
    }

    fn compute_field_origin(
        &self,
        value: Val,
        ty: TypeId,
        projections: &[Projection],
        all: &Procs,
        depth: usize,
    ) -> Option<Path> {
        if depth > 24 {
            return None;
        }

        let steps = projections
            .iter()
            .map(|p| match p {
                Projection::Field(n) => Some(Step::Field(*n)),
                Projection::Element(n) => Some(Step::Element(*n)),
                Projection::Deref => Some(Step::Deref),
                Projection::DynamicElement(_) => None,
            })
            .collect::<Option<Vec<_>>>()?;

        for def in self.values.get(&value).into_iter().flatten() {
            match def {
                Def::Call(callee, args, index) => {
                    let path = all
                        .get(callee)?
                        .return_fields
                        .get(&(*index, steps.clone()))?;
                    let mut path = path.clone();

                    path.root = self.allocation_root(&path.root, value, args)?;

                    return self.substitute(&path, args, all, &mut Seen::default(), depth + 1);
                }
                Def::Copy(source) if *source != value => {
                    return self.field_origin(*source, ty, projections, all, depth + 1);
                }
                _ => {}
            }
        }

        let root = self.places.existing(value, ty)?;
        let field = projections
            .iter()
            .try_fold(root, |p, projection| self.places.projected(p, *projection));

        if let Some(sources) = field.and_then(|p| self.writes.get(&p)) {
            if !(self.return_definition(field?)
                || self.field_defined_before_uses(root, field?)
                || !self.writes.contains_key(&root) && self.empty_field_default(root, projections))
            {
                return None;
            }

            let mut origin = None;

            for source in sources {
                if self
                    .return_guard(*source, all, &mut Seen::default())?
                    .is_some()
                {
                    return None;
                }

                let path = self.trace(*source, all, &mut Seen::default(), depth + 1)?;

                if origin.as_ref().is_some_and(|old| old != &path) {
                    return None;
                }

                origin = Some(path);
            }

            return origin;
        }

        if let Some(field_ty) = field.and_then(|p| self.places.types.get(&p))
            && matches!(
                self.compiler.ty.types.kind(*field_ty),
                TypeKind::String
                    | TypeKind::Array {
                        kind: super::ArrayKind::View | super::ArrayKind::Resizable,
                        ..
                    }
            )
        {
            let mut data = projections.to_vec();

            data.push(Projection::Field(jaic::intern::Sym::intern("data")));

            if let Some(path) = self.field_origin(value, ty, &data, all, depth + 1) {
                return Some(path);
            }
        }

        for (prefix, prefix_ty, sources, tail) in self.stored_field_prefixes(root, ty, projections)
        {
            if !(self.return_definition(prefix) || self.field_defined_before_uses(root, prefix)) {
                continue;
            }

            let mut origin = None;

            for source in sources {
                let path = self.field_origin(*source, prefix_ty, tail, all, depth + 1)?;

                if origin.as_ref().is_some_and(|old| old != &path) {
                    return None;
                }

                origin = Some(path);
            }

            return origin;
        }

        if let Some(source) = self.return_source(root)
            && source != value
            && (self.return_definition(root) || self.empty_field_default(root, projections))
        {
            return self.field_origin(source, ty, projections, all, depth + 1);
        }

        // Memory-class results share one physical return slot across branches.
        // Different headers can still select exactly the same storage origin.
        if self.return_mode.get()
            && !self.exposed.contains(&self.places.root_of(root))
            && self.return_definition(root)
        {
            let mut origin = None;

            for source in self.writes.get(&root)? {
                let path = self.field_origin(*source, ty, projections, all, depth + 1)?;

                if origin.as_ref().is_some_and(|old| old != &path) {
                    return None;
                }

                origin = Some(path);
            }

            return origin;
        }

        None
    }
}

impl Resolver<'_> {
    // An aggregate assignment defines its nested fields through the stored header.
    // Only ordinary value records participate; unions and overlays need alias facts.
    pub(super) fn stored_field_prefixes<'b>(
        &'b self,
        root: usize,
        ty: TypeId,
        projections: &'b [Projection],
    ) -> impl Iterator<Item = (usize, TypeId, &'b [Val], &'b [Projection])> + 'b {
        let ordinary = self.compiler.ty.types.as_struct(ty).is_some_and(|st| {
            let info = self.compiler.ty.types.struct_info(st);
            !info.is_union && !info.fields.iter().any(|f| f.overlay)
        });

        (1..projections.len()).rev().filter_map(move |split| {
            if !ordinary
                || self.writes.contains_key(&root)
                || self.exposed.contains(&self.places.root_of(root))
                || !projections[..split]
                    .iter()
                    .all(|p| matches!(p, Projection::Field(_)))
            {
                return None;
            }

            let prefix = projections[..split]
                .iter()
                .try_fold(root, |p, field| self.places.projected(p, *field))?;
            let ty = *self.places.types.get(&prefix)?;
            let st = self.compiler.ty.types.as_struct(ty)?;
            let info = self.compiler.ty.types.struct_info(st);

            if info.is_union || info.fields.iter().any(|f| f.overlay) {
                return None;
            }

            Some((
                prefix,
                ty,
                self.writes.get(&prefix)?.as_slice(),
                &projections[split..],
            ))
        })
    }

    // An early return of a different aggregate does not require this aggregate's
    // fields to have been initialized. Cut paths at the field definition and check
    // the uses of this header, rather than every return in the procedure.
    fn field_defined_before_uses(&self, root: usize, field: usize) -> bool {
        if self.exposed.contains(&self.places.root_of(root)) {
            return false;
        }

        let (value, ty) = self.places.paths[root].0;
        let mut queue = std::collections::VecDeque::from([0]);
        let mut seen = vec![false; self.body.blocks.len()];

        while let Some(i) = queue.pop_front() {
            if std::mem::replace(&mut seen[i], true) {
                continue;
            }

            let block = &self.body.blocks[i];
            let mut defined = false;

            for event in &block.events {
                if matches!(event, Event::Store{place,ty,..} if self.places.existing(*place,*ty)==Some(field))
                {
                    defined = true;
                    break;
                }

                let used = match event {
                    Event::Return {
                        value: source,
                        ty: source_ty,
                        ..
                    }
                    | Event::Store {
                        value: source,
                        ty: source_ty,
                        ..
                    } => *source == value && *source_ty == ty,
                    Event::Call {
                        args, ..
                    }
                    | Event::IndirectCall {
                        args, ..
                    } => args.iter().any(|a| {
                        (a.ty == ty || self.compiler.ty.types.pointee(a.ty) == Some(ty))
                            && super::value(a) == Some(value)
                    }),
                    Event::Copy {
                        source, ..
                    } => *source == value,
                    _ => false,
                };

                if used {
                    return false;
                }
            }

            if !defined {
                queue.extend(&block.successors);
            }
        }

        true
    }
}

impl Resolver<'_> {
    pub(super) fn return_guard(
        &self,
        v: Val,
        all: &Procs,
        visiting: &mut Seen,
    ) -> Option<Option<(usize, u64)>> {
        if !visiting.insert(v) {
            return None;
        }

        if let Some(cast) = self.address_casts.get(&v).filter(|c| c.to_pointer) {
            let original =
                self.integer_address_source(cast.source, all, &mut Seen::default(), 0)?;
            let guard = self.return_guard(original, all, visiting);

            visiting.remove(v);

            return guard;
        }

        let mut guard = None;

        for def in self.values.get(&v)? {
            let next = match def {
                Def::Load(p, _) => {
                    if !self.places.paths[*p].1.is_empty() {
                        None
                    } else if let Some(writes) = self.writes.get(p) {
                        let [value] = writes.as_slice() else {
                            return None;
                        };
                        self.return_guard(*value, all, visiting)?
                    } else {
                        None
                    }
                }
                Def::Copy(value) => self.return_guard(*value, all, visiting)?,
                Def::Resize(_, args) => {
                    if args.first()?.constant == Some(0) {
                        None
                    } else {
                        self.mode_guard(args.first()?, u64::from(!self.allocation_mode.get()), all)?
                    }
                }
                Def::Call(callee, args, index) => {
                    let summary = all.get(callee)?;
                    let (_, condition) = if self.allocation_mode.get() {
                        summary
                            .allocations
                            .get(index)
                            .or_else(|| summary.returns.get(index))?
                    } else {
                        summary
                            .allocations
                            .get(index)
                            .filter(|(_, g)| {
                                g.is_some_and(|(f, c)| {
                                    args.iter().any(|a| a.formal == f && a.constant == Some(c))
                                })
                            })
                            .or_else(|| summary.returns.get(index))?
                    };

                    if let Some((formal, expected)) = condition {
                        self.mode_guard(args.iter().find(|a| a.formal == *formal)?, *expected, all)?
                    } else {
                        None
                    }
                }
                Def::Indirect(callee, args, index) => {
                    self.indirect_return(*callee, args, *index, all, &mut Seen::default(), 0)?;
                    None
                }
                Def::Address(_) | Def::Borrow(_) | Def::Parameter(_) => None,
            };

            if guard.is_some() && next != guard {
                return None;
            }

            guard = next;
        }

        visiting.remove(v);
        Some(guard)
    }

    pub(super) fn mode_guard(
        &self,
        mode: &LifetimeArgument,
        expected: u64,
        all: &Procs,
    ) -> Option<Option<(usize, u64)>> {
        if let Some(actual) = mode.constant {
            return (actual == expected).then_some(None);
        }

        let path = self.trace(value(mode)?, all, &mut Seen::default(), 0)?;
        let Root::Parameter(formal) = path.root else {
            return None;
        };

        path.steps.is_empty().then_some(Some((formal, expected)))
    }

    pub(super) fn result_carries_storage(&self, ty: TypeId, path: &Path) -> bool {
        if self.compiler.ir_ty(ty).is_none()
            || self.compiler.ty.types.is_pointer(ty)
            || matches!(self.compiler.ty.types.kind(ty), TypeKind::Proc(_))
        {
            return true;
        }

        let Root::Parameter(formal) = path.root else {
            return false;
        };

        path.steps.is_empty()
            && self.params.values().any(|(n, t)| {
                *n == formal
                    && self.compiler.ir_ty(*t).is_some()
                    && !self.compiler.ty.types.is_pointer(*t)
            })
    }
}

impl Resolver<'_> {
    pub(super) fn infer_return_origins(
        &mut self,
        next: &mut Summary,
        all: &Procs,
        live: &super::flow::Live,
    ) {
        self.field_origins.borrow_mut().clear();
        self.return_mode.set(true);
        next.returns.clone_from(&self.return_contracts);
        next.return_fields.clear();
        next.adjusted_returns.clear();
        next.allocations.clear();
        let mut returns = HashMap::default();
        let mut elements = HashMap::default();
        let mut fields: HashMap<usize, HashMap<Vec<super::Step>, super::Path>> = HashMap::default();

        for (value, event) in self.returned_values(live) {
            if let Event::Return {
                index,
                ty,
                constant,
                ..
            } = event
            {
                if self.adjusted_pointer(value, all, &mut Seen::default(), 0) {
                    next.adjusted_returns.insert(*index);
                }

                let selected: HashMap<_, _> = self
                    .storage_fields(*ty, 0)
                    .into_iter()
                    .filter_map(|projections| {
                        let origin = self.field_origin(value, *ty, &projections, all, 0)?;

                        if matches!(origin.root, Root::Local(_)) {
                            return None;
                        }

                        let steps = projections
                            .into_iter()
                            .map(|p| match p {
                                super::Projection::Field(n) => super::Step::Field(n),
                                _ => unreachable!(),
                            })
                            .collect();
                        Some((steps, origin))
                    })
                    .collect();

                if let Some(old) = fields.get_mut(index) {
                    old.retain(|path, origin| selected.get(path) == Some(origin));
                } else {
                    fields.insert(*index, selected);
                }

                if *constant == Some(0)
                    && (self.compiler.ty.types.is_pointer(*ty)
                        || matches!(self.compiler.ty.types.kind(*ty), TypeKind::Proc(_)))
                {
                    continue;
                }

                let element = self.element(value, all).filter(|(p, s)| {
                    matches!(p.root, Root::Parameter(_))
                        && !matches!(s, Selector::Local(_) | Selector::Unknown)
                });

                elements
                    .entry(*index)
                    .and_modify(|old| {
                        if old != &element {
                            *old = None;
                        }
                    })
                    .or_insert(element);
                let path = self
                    .trace(value, all, &mut Seen::default(), 0)
                    .filter(|p| self.result_carries_storage(*ty, p))
                    .filter(|p| {
                        matches!(
                            p.root,
                            Root::Parameter(_)
                                | Root::Heap
                                | Root::CallerAllocator
                                | Root::AllocatorParameter(_)
                                | Root::AllocatorDefault(_)
                                | Root::Temporary
                                | Root::Watermark
                                | Root::Until(_)
                        )
                    })
                    .zip(self.return_guard(value, all, &mut Seen::default()));

                returns
                    .entry(*index)
                    .and_modify(|previous| {
                        if previous != &path {
                            *previous = None;
                        }
                    })
                    .or_insert(path);
            }
        }

        for (index, selected) in fields {
            for (path, origin) in selected {
                next.return_fields.insert((index, path), origin);
            }
        }

        for (index, element) in elements {
            if let Some(e) = element {
                next.elements.insert(index, e);
            }
        }

        for (index, path) in returns {
            if let Some(path) = path {
                if index == 0
                    && self
                        .compiler
                        .proc_has_note(self.body.procedure, "ValidUntilNextCall")
                {
                    continue;
                }

                next.returns.insert(index, path);
            }
        }

        self.field_origins.borrow_mut().clear();
        self.allocation_mode.set(true);
        let mut allocations = HashMap::default();

        for (value, event) in self.returned_values(live) {
            if let Event::Return {
                index,
                ty,
                constant,
                ..
            } = event
            {
                if *constant == Some(0) && self.compiler.ty.types.is_pointer(*ty) {
                    continue;
                }

                let path = self
                    .trace(value, all, &mut Seen::default(), 0)
                    .filter(|p| {
                        !matches!(p.root, Root::Local(_)) && self.result_carries_storage(*ty, p)
                    })
                    .zip(self.return_guard(value, all, &mut Seen::default()));

                allocations
                    .entry(*index)
                    .and_modify(|old| {
                        if *old != path {
                            *old = None;
                        }
                    })
                    .or_insert(path);
            }
        }

        for (index, path) in allocations {
            if let Some(path) = path
                && path.1.is_some()
                && next.returns.get(&index) != Some(&path)
            {
                next.allocations.insert(index, path);
            }
        }

        self.allocation_mode.set(false);
        self.return_mode.set(false);
        self.field_origins.borrow_mut().clear();
    }

    /// Every reached `return` of a result, with the value it gives. An aggregate result has one
    /// place that each `return` stores to; where they store different values, a `return` gives the
    /// one it just stored, and one that stores an empty descriptor carries no storage to join.
    fn returned_values(&self, live: &super::flow::Live) -> Vec<(Val, &Event)> {
        let mut out = Vec::new();

        for (_, block) in self
            .body
            .blocks
            .iter()
            .enumerate()
            .filter(|(i, _)| live.contains(*i))
        {
            for (at, event) in block.events.iter().enumerate() {
                let Event::Return {
                    value,
                    ty,
                    ..
                } = event
                else {
                    continue;
                };
                let stored = self
                    .places
                    .existing(*value, *ty)
                    .filter(|&p| self.rewritten(p) && self.return_source(p).is_none())
                    .and_then(|p| self.just_stored(&block.events[..at], p));

                match stored {
                    Some(stored) if self.empty_values.contains(&stored) => {}
                    Some(stored) => out.push((stored, event)),
                    None => out.push((*value, event)),
                }
            }
        }

        out
    }

    fn rewritten(&self, place: usize) -> bool {
        self.writes.get(&place).is_some_and(|w| w.len() > 1)
    }

    /// The value the end of `events` stores to `place`, when nothing runs after that store.
    fn just_stored(&self, events: &[Event], place: usize) -> Option<Val> {
        for event in events.iter().rev() {
            match event {
                Event::Store {
                    place: to,
                    value,
                    ty,
                    ..
                } if self.places.existing(*to, *ty) == Some(place) => return Some(*value),
                Event::Store {
                    ..
                }
                | Event::Load {
                    ..
                }
                | Event::Return {
                    ..
                }
                | Event::StatementEnd {
                    ..
                } => {}
                _ => return None,
            }
        }

        None
    }
}

// A private field's unique source must have been written before this load on
// every incoming path; textual uniqueness alone also includes future stores.
fn ordered_load_sources(
    body: &super::LifetimeBody,
    places: &super::Places,
    unique: &HashMap<usize, Val>,
    owned: &HashSet<usize>,
) -> HashMap<Val, Val> {
    let mut stores = HashMap::<usize, Vec<(usize, usize, Val)>>::default();

    for (block, events) in body.blocks.iter().enumerate() {
        for (ordinal, event) in events.events.iter().enumerate() {
            if let Event::Store {
                place,
                value,
                ty,
                ..
            } = *event
                && let Some(place) = places.existing(place, ty)
                && unique.get(&place) == Some(&value)
                && owned.contains(&places.root_of(place))
                && !places.paths[place].1.is_empty()
            {
                stores
                    .entry(place)
                    .or_default()
                    .push((block, ordinal, value));
            }
        }
    }

    let mut result = HashMap::default();

    if stores.is_empty() {
        return result;
    }

    let edges: Vec<_> = body.blocks.iter().map(|b| b.successors.clone()).collect();
    let parents = super::flow::dominators(&edges);

    for (block, events) in body.blocks.iter().enumerate() {
        for (ordinal, event) in events.events.iter().enumerate() {
            if let Event::Load {
                place,
                value,
                ty,
                ..
            } = *event
                && let Some(place) = places.existing(place, ty)
                && let Some(sites) = stores.get(&place)
                && let Some(&(_, _, source)) = sites.iter().find(|&&(from, at, _)| {
                    if from == block {
                        at < ordinal
                    } else {
                        dominates(&parents, from, block)
                    }
                })
            {
                result.insert(value, source);
            }
        }
    }

    result
}

/// A field of caller-owned memory (`h.storage` through a parameter) that is loaded after
/// this body stored the only value it ever stores there, with nothing on any path in between
/// that could write memory. The load yields that value, not what the field held on entry.
///
/// ```jai
/// replace_then_free :: (h: *Holder, new: *int) { h.storage = new; free(h.storage); }  // frees `new`
/// free_then_replace :: (h: *Holder, new: *int) { free(h.storage); h.storage = new; }  // frees the old value
/// ```
///
/// The stores that reach a block are the ones every path into it agrees on, so a store before a
/// branch or a loop still counts, and one made on only some paths does not.
pub(super) fn stored_loads(
    body: &super::LifetimeBody,
    places: &super::Places,
    unique: &HashMap<usize, Val>,
    owned: &HashSet<usize>,
    calls: &Procs,
) -> HashMap<Val, Val> {
    type Stored = HashMap<usize, Val>;
    let local = |place: usize| owned.contains(&places.root_of(place)) && !places.unresolved(place);
    let outside = |place: usize| !local(place) && !places.paths[place].1.is_empty();
    // What one block leaves stored, given what reached it; loads of stored places go to `found`.
    let run = |block: &jaic::ide::lifetimes::LifetimeBlock,
               mut stored: Stored,
               mut found: Option<&mut HashMap<Val, Val>>| {
        for event in &block.events {
            match *event {
                Event::Store {
                    place,
                    value,
                    ty,
                    ..
                } => match places.existing(place, ty) {
                    Some(place) if outside(place) && unique.get(&place) == Some(&value) => {
                        stored.insert(place, value);
                    }
                    Some(place) if local(place) => {}
                    _ => stored.clear(),
                },
                Event::Load {
                    place,
                    value,
                    ty,
                    ..
                } => {
                    if let Some(place) = places.existing(place, ty)
                        && let Some(&source) = stored.get(&place)
                        && let Some(found) = found.as_deref_mut()
                    {
                        found.insert(value, source);
                    }
                }
                _ if leaves_memory(event) => {}
                Event::Call {
                    callee,
                    expands: false,
                    ..
                } if calls.get(callee).is_some_and(|c| c.writes_no_memory) => {}
                _ => stored.clear(),
            }
        }

        stored
    };
    // Forward to a fixed point; a block no path has reached yet agrees with whatever arrives first.
    let mut entering: Vec<Option<Stored>> = vec![None; body.blocks.len()];

    entering[0] = Some(Stored::default());
    let mut pending = vec![0];

    while let Some(at) = pending.pop() {
        let Some(start) = entering[at].clone() else {
            continue;
        };
        let leaving = run(&body.blocks[at], start, None);

        for &next in &body.blocks[at].successors {
            let merged = match &entering[next] {
                None => leaving.clone(),
                Some(old) => old
                    .iter()
                    .filter(|(place, value)| leaving.get(place) == Some(value))
                    .map(|(&place, &value)| (place, value))
                    .collect(),
            };

            if entering[next].as_ref() != Some(&merged) {
                entering[next] = Some(merged);
                pending.push(next);
            }
        }
    }

    let mut result = HashMap::default();

    for (block, start) in body.blocks.iter().zip(entering) {
        run(block, start.unwrap_or_default(), Some(&mut result));
    }

    result
}


/// Whether `event` leaves every place of memory as it was: it reads, computes or ends a scope.
fn leaves_memory(event: &Event) -> bool {
    matches!(
        event,
        Event::Indirect { .. }
            | Event::IteratorCopy { .. }
            | Event::ContextRead { .. }
            | Event::ContextSet { .. }
            | Event::ContextAlias { .. }
            | Event::CallContract { .. }
            | Event::Expression { .. }
            | Event::Use { .. }
            | Event::Address { .. }
            | Event::Field { .. }
            | Event::Copy { .. }
            | Event::Offset { .. }
            | Event::IntegerBinary { .. }
            | Event::Index { .. }
            | Event::Borrow { .. }
            | Event::View { .. }
            | Event::Local { .. }
            | Event::Parameter { .. }
            | Event::ReadMemory { .. }
            | Event::EmptyDescriptor { .. }
            | Event::Procedure { .. }
            | Event::StatementEnd { .. }
            | Event::ScopeEnd { .. }
            | Event::Branch { .. }
            | Event::Return { .. }
            | Event::StaticChoice { .. }
    )
}

/// Whether a body writes no memory that outlives it: every event leaves memory as it was, stores
/// into one of the body's own locals, or calls a procedure that does the same.
///
/// ```jai
/// peek  :: (c: *Cell) -> int { return c.storage.*; }  // writes nothing
/// reset :: (c: *Cell) { c.storage = null; }           // writes caller memory
/// ```
pub(super) fn writes_no_memory(
    body: &super::LifetimeBody,
    places: &super::Places,
    owned: &HashSet<usize>,
    calls: &Procs,
) -> bool {
    body.blocks
        .iter()
        .flat_map(|b| &b.events)
        .all(|event| match *event {
            Event::Store {
                place,
                ty,
                ..
            } => places
                .existing(place, ty)
                .is_some_and(|p| owned.contains(&places.root_of(p)) && !places.unresolved(p)),
            Event::Load {
                ..
            } => true,
            Event::Call {
                callee,
                expands: false,
                ..
            } => calls.get(callee).is_some_and(|c| c.writes_no_memory),
            _ => leaves_memory(event),
        })
}

fn dominates(parents: &[Option<usize>], ancestor: usize, mut node: usize) -> bool {
    while let Some(parent) = parents[node] {
        if node == ancestor {
            return true;
        }

        if parent == node {
            return false;
        }

        node = parent;
    }

    false
}
