//! Canonical projections. Descriptor storage and an element's address are distinct:
//! projecting `.inner` through an outer element does not make inner storage part of outer storage.
use jaic::fxhash::{HashMap, HashSet};
use jaic::ide::lifetimes::{LifetimeBody, LifetimeEvent as Event, LifetimeOperand};
use jaic::intern::Sym;
use jaic::ir::Val;
use jaic::types::TypeId;

mod context;

mod subscripts;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Projection {
    Field(Sym),
    Element(i128),
    DynamicElement(Val),
    Deref,
}

#[derive(Clone, Default)]
pub(super) struct Places {
    pub paths: Vec<((Val, TypeId), Vec<Projection>)>,
    root_ids: HashMap<(Val, TypeId), usize>,
    child_ids: HashMap<(usize, Projection), usize>,
    values: HashMap<(Val, TypeId), usize>,
    pub types: HashMap<usize, TypeId>,
    pub indirect: HashSet<usize>,
    /// A built-in descriptor's data field, not a user field named data.
    pub data: HashMap<usize, (usize, jaic::source::Span)>,
    pub descriptor_fields: HashMap<usize, usize>,
    children: HashMap<usize, Vec<usize>>,
    parents: Vec<Option<usize>>,
    roots: Vec<usize>,
    stable_parameters: jaic::fxhash::HashSet<Val>,
    /// Elements selected by a local variable, under that variable: `a[k]` names the same
    /// element wherever it appears, until `k` is written or `a`'s address is taken.
    subscripted: HashMap<Val, Vec<usize>>,
    /// The same elements, under their collection and everything that holds it.
    selected_under: HashMap<usize, Vec<usize>>,
    /// Element addresses that need no forgetting where they are evaluated.
    followed: jaic::fxhash::HashSet<Val>,
}

impl Places {
    pub(super) fn new(compiler: &jaic::sema::Compiler, body: &LifetimeBody) -> Self {
        let mut this = Self::default();
        // Lowering emits each projection after its base. Definitions precede their uses even
        // when a later block is checked before an earlier block's cleanup is filled in.
        let events: Vec<_> = body.blocks.iter().flat_map(|b| &b.events).collect();
        let contexts = context::aliases(body);
        let slots: HashMap<_, _> = body.slot_aliases.iter().copied().collect();
        let variables = subscripts::variables(body, &events);

        for event in &events {
            let typed = match **event {
                Event::Store {
                    place,
                    ty,
                    ..
                }
                | Event::Load {
                    place,
                    ty,
                    ..
                }
                | Event::Initialize {
                    place,
                    ty,
                    ..
                }
                | Event::Address {
                    place,
                    ty,
                    ..
                } => Some((place, ty)),
                Event::Expression {
                    operand: LifetimeOperand::Place(v),
                    ty,
                    ..
                } => Some((v, ty)),
                Event::Field {
                    base: LifetimeOperand::Place(v),
                    base_ty,
                    ..
                } => Some((v, base_ty)),
                _ => None,
            };

            if let Some((value, ty)) = typed
                && let Some(&canonical) = slots.get(&value)
            {
                let id = this.place(canonical, ty);

                this.values.insert((value, ty), id);
            }
        }

        for event in &events {
            let typed = match **event {
                Event::Expression {
                    operand: LifetimeOperand::Place(v),
                    ty,
                    ..
                } => Some((v, ty)),
                Event::Field {
                    base: LifetimeOperand::Place(v),
                    base_ty,
                    ..
                } => Some((v, base_ty)),
                _ => None,
            };

            if let Some((value, ty)) = typed
                && let Some(&source) = contexts.get(&value)
            {
                let id = this.place(source, ty);

                this.values.insert((value, ty), id);
            }
        }

        let mut globals = HashMap::default();

        for event in &events {
            if let Event::Expression {
                operand: LifetimeOperand::Place(v),
                ty,
                entity: Some(entity),
                ..
            } = **event
                && let jaic::sema::scope::EntityState::Done(jaic::sema::scope::Resolved::Global {
                    storage,
                    ..
                }) = compiler.entity(entity).state
            {
                let key = match storage {
                    jaic::ir::Storage::Data(id) => (false, id.0, ty),
                    jaic::ir::Storage::Foreign(id) => (true, id.0, ty),
                };
                let id = *globals.entry(key).or_insert_with(|| this.place(v, ty));

                this.values.insert((v, ty), id);
            }
        }

        // A single, unexposed pointer slot is an immutable SSA source for this body.
        // Repeated loads must project from the same holder, including pointer parameters.
        let mut pointer_stores = HashMap::<Val, Vec<(Val, usize, usize)>>::default();
        let exposed_slots: jaic::fxhash::HashSet<_> = events
            .iter()
            .filter_map(|e| match **e {
                Event::Address {
                    place, ..
                } => Some(place),
                _ => None,
            })
            .collect();

        for (block, b) in body.blocks.iter().enumerate() {
            for (ordinal, event) in b.events.iter().enumerate() {
                if let Event::Store {
                    place,
                    value,
                    ty,
                    ..
                } = *event
                    && compiler.ty.types.is_pointer(ty)
                {
                    pointer_stores
                        .entry(place)
                        .or_default()
                        .push((value, block, ordinal));
                }
            }
        }

        for (block, b) in body.blocks.iter().enumerate() {
            for (ordinal, event) in b.events.iter().enumerate() {
                if let Event::Parameter {
                    incoming,
                    place,
                    ty,
                    ..
                } = *event
                    && compiler.ty.types.is_pointer(ty)
                    && !exposed_slots.contains(&place)
                    && pointer_stores.get(&place).is_some_and(|s| s.len() == 1)
                {
                    this.stable_parameters.insert(incoming);
                    let root = this.place(incoming, ty);

                    this.values.insert((place, ty), root);
                }

                if let Event::Load {
                    place,
                    value,
                    ty,
                    ..
                } = *event
                    && compiler.ty.types.is_pointer(ty)
                    && !exposed_slots.contains(&place)
                    && let Some([(source, from, at)]) =
                        pointer_stores.get(&place).map(Vec::as_slice)
                    && ((*from == block && *at < ordinal) || (*from == 0 && block != 0))
                {
                    let source = this.place(*source, ty);

                    this.values.insert((value, ty), source);
                }
            }
        }

        for event in &events {
            match **event {
                Event::Field {
                    base,
                    result: LifetimeOperand::Place(result),
                    name,
                    indirect,
                    descriptor,
                    base_ty,
                    result_ty,
                    span,
                } => {
                    let (LifetimeOperand::Place(base) | LifetimeOperand::Value(base)) = base else {
                        continue;
                    };
                    let mut parent = this.place(base, base_ty);

                    if indirect {
                        parent = this.project(parent, Projection::Deref);
                    }

                    this.types.insert(
                        parent,
                        if indirect {
                            compiler.ty.types.pointee(base_ty).unwrap()
                        } else {
                            base_ty
                        },
                    );
                    let field = this.project(parent, Projection::Field(name));

                    this.values.insert((result, result_ty), field);
                    this.types.insert(field, result_ty);

                    if descriptor {
                        this.descriptor_fields.insert(field, parent);

                        if name.as_str() == "data" {
                            this.data.insert(field, (parent, span));
                        }
                    }
                }
                Event::Index {
                    base,
                    result,
                    base_ty,
                    result_ty,
                    index,
                    ..
                } => {
                    let parent = this.place(base, base_ty);
                    let element = match index {
                        Some(i) => this.project(parent, Projection::Element(i.into())),
                        None => this.element(parent, result, &variables, event),
                    };

                    this.values.insert((result, result_ty), element);
                    this.types.insert(element, result_ty);
                }
                _ => {}
            }
        }

        for event in events {
            if let Event::Indirect {
                place,
                ty,
            } = *event
            {
                let id = this.place(place, ty);

                this.indirect.insert(id);
            }

            if let Event::Expression {
                operand: LifetimeOperand::Place(v),
                ty,
                ..
            } = *event
            {
                let id = this.place(v, ty);

                this.types.insert(id, ty);
            }
        }

        this
    }

    /// The element a subscript that is not a constant names.
    fn element(
        &mut self,
        parent: usize,
        result: Val,
        variables: &HashMap<Val, Val>,
        event: &Event,
    ) -> usize {
        let variable = match *event {
            Event::Index {
                subscript, ..
            } => variables.get(&subscript).copied(),
            _ => None,
        };
        let Some(variable) = variable else {
            return self.project(parent, Projection::DynamicElement(result));
        };
        let element = self.project(parent, Projection::DynamicElement(variable));

        self.followed.insert(result);
        push_once(self.subscripted.entry(variable).or_default(), element);

        for base in std::iter::successors(Some(parent), |&p| self.parents[p]) {
            push_once(self.selected_under.entry(base).or_default(), element);
        }

        element
    }

    /// Whether the element at `result` is forgotten by writes, not by being evaluated.
    pub(super) fn follows_variable(&self, result: Val) -> bool {
        self.followed.contains(&result)
    }

    /// Elements that may name another one once `variable` is written.
    pub(super) fn selected_by(&self, variable: Val) -> &[usize] {
        self.subscripted.get(&variable).map_or(&[], Vec::as_slice)
    }

    /// Elements that may name another one once something may write through `base`.
    pub(super) fn selected_within(&self, base: usize) -> &[usize] {
        self.selected_under.get(&base).map_or(&[], Vec::as_slice)
    }

    pub(super) fn place(&mut self, value: Val, ty: TypeId) -> usize {
        if let Some(&id) = self.values.get(&(value, ty)) {
            return id;
        }

        let id = self.intern_root((value, ty));

        self.values.insert((value, ty), id);
        id
    }

    fn intern_root(&mut self, root: (Val, TypeId)) -> usize {
        if let Some(&id) = self.root_ids.get(&root) {
            return id;
        }

        let id = self.paths.len();

        self.paths.push((root, Vec::new()));
        self.parents.push(None);
        self.roots.push(id);
        self.root_ids.insert(root, id);
        id
    }

    pub(super) fn project(&mut self, base: usize, projection: Projection) -> usize {
        if let Some(&id) = self.child_ids.get(&(base, projection)) {
            return id;
        }

        let (root, mut path) = self.paths[base].clone();

        path.push(projection);
        let id = self.paths.len();

        self.paths.push((root, path));
        self.parents.push(Some(base));
        self.roots.push(self.roots[base]);
        self.child_ids.insert((base, projection), id);
        self.children.entry(base).or_default().push(id);
        id
    }

    /// The place with no projections that `place` hangs off.
    pub(super) fn root_of(&self, place: usize) -> usize {
        self.roots[place]
    }

    pub(super) fn contains(&self, parent: usize, child: usize) -> bool {
        let (a, pa) = &self.paths[parent];
        let (b, pb) = &self.paths[child];

        a == b && pb.starts_with(pa)
    }

    pub(super) fn import(&mut self, other: &Self, id: usize) -> usize {
        let (root, path) = &other.paths[id];
        let mut target = self.intern_root(*root);

        for &projection in path {
            target = self.project(target, projection);
        }

        if let Some(&ty) = other.types.get(&id) {
            self.types.insert(target, ty);
        }

        if let Some(&(owner, span)) = other.data.get(&id) {
            let owner = self.import(other, owner);

            self.data.insert(target, (owner, span));
        }

        target
    }

    pub(super) fn unresolved(&self, place: usize) -> bool {
        self.paths[place].1.contains(&Projection::Deref) || self.under_indirect(place)
    }

    fn under_indirect(&self, place: usize) -> bool {
        !self.indirect.is_empty()
            && std::iter::once(place)
                .chain(self.ancestors(place))
                .any(|base| self.indirect.contains(&base))
    }

    pub(super) fn stable_projection(&self, place: usize) -> bool {
        let ((root, _), path) = &self.paths[place];

        self.stable_parameters.contains(root)
            && path.first() == Some(&Projection::Deref)
            && path.iter().filter(|p| **p == Projection::Deref).count() == 1
            && !self.under_indirect(place)
    }

    pub(super) fn ancestors(&self, place: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(self.parents[place], |&p| self.parents[p])
    }

    pub(super) fn existing(&self, value: Val, ty: TypeId) -> Option<usize> {
        self.values.get(&(value, ty)).copied()
    }

    pub(super) fn lookup(&self, other: &Self, place: usize) -> Option<usize> {
        let (root, path) = &other.paths[place];

        path.iter()
            .try_fold(*self.root_ids.get(root)?, |at, projection| {
                self.child_ids.get(&(at, *projection)).copied()
            })
    }

    pub(super) fn projected(&self, parent: usize, projection: Projection) -> Option<usize> {
        self.child_ids.get(&(parent, projection)).copied()
    }

    pub(super) fn descendants(&self, parent: usize) -> Vec<usize> {
        let mut result = Vec::new();
        let mut queue = self.children.get(&parent).cloned().unwrap_or_default();

        while let Some(id) = queue.pop() {
            result.push(id);

            if let Some(children) = self.children.get(&id) {
                queue.extend(children);
            }
        }

        result
    }

    pub(super) fn copied_fields(&mut self, target: usize, source: usize) -> Vec<(usize, usize)> {
        let mut pairs = Vec::new();

        // Either side can introduce the field: a returned aggregate's output buffer
        // need not have an explicit member expression in this body.
        for (from, to, reverse) in [(target, source, false), (source, target, true)] {
            let depth = self.paths[from].1.len();

            for id in self.descendants(from) {
                let suffix = self.paths[id].1[depth..].to_vec();
                let mut other = to;

                for projection in suffix {
                    other = self.project(other, projection);
                }

                pairs.push(if reverse {
                    (other, id)
                } else {
                    (id, other)
                });
            }
        }

        pairs.sort_unstable();
        pairs.dedup();
        pairs
    }
}

fn push_once(list: &mut Vec<usize>, item: usize) {
    if !list.contains(&item) {
        list.push(item);
    }
}
