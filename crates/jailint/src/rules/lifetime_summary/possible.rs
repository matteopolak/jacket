//! Every place a value may come from, over all the definitions, stores and calls that may have
//! produced it. `trace` says where a value certainly comes from; this never makes a guess of
//! several into a certainty.
use jaic::intern::Sym;

use super::{
    ArrayKind, Def, Effect, Event, HashMap, HashSet, Kind, LifetimeArgument, Path, ProcId, Procs,
    Projection, Resolver, Root, Step, Summary, TypeId, TypeKind, Val, value,
};

/// How many values one search looks at before it gives up.
const MOST: usize = 512;

/// How many values the searches looked at (the statistics `JAILINT_LIFETIME_STATS` asks for).
pub(super) static SEARCHED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The storage behind some steps from what a value points at, or from the value itself where it
/// is an aggregate: `(p, _, [next, *])` is what `p.next` points at. With the type of the value,
/// where it is known.
type Query = (Val, Option<TypeId>, Vec<Step>);

/// How a search goes through a call.
#[derive(Clone, Copy, PartialEq)]
enum Calls {
    /// To what the callee's summary says it may return.
    Summarized,
    /// To every argument, for a use that nothing may be left out of.
    Arguments,
}

struct Search<'s, 'a> {
    resolver: &'s Resolver<'a>,
    all: &'s Procs,
    calls: Calls,
    seen: HashSet<Query>,
    pending: Vec<Query>,
    found: HashSet<Path>,
}

impl Resolver<'_> {
    /// Where the storage of a query may come from.
    fn possible(&self, query: Query, calls: Calls, all: &Procs) -> HashSet<Path> {
        let mut search = Search {
            resolver: self,
            all,
            calls,
            seen: HashSet::default(),
            pending: Vec::new(),
            found: HashSet::default(),
        };

        search.push(query);

        while let Some((value, ty, steps)) = search.pending.pop() {
            for def in self.values.get(&value).into_iter().flatten() {
                search.definition((value, ty), def, &steps);
            }

            // An aggregate's value is the address of the place that holds it.
            if let Some(ty) = ty
                && self.compiler.ir_ty(ty).is_none()
                && let Some(place) = self.places.existing(value, ty)
            {
                search.place(place, &steps);
            }

            if let Some(cast) = self.address_casts.get(&value).filter(|c| c.to_pointer)
                && let Some(source) =
                    self.integer_address_source(cast.source, all, &mut super::Seen::default(), 0)
            {
                search.push((source, None, steps));
            }
        }

        SEARCHED.fetch_add(search.seen.len(), std::sync::atomic::Ordering::Relaxed);
        search.found
    }

    /// Whether `value`, or its member `projections`, may point into temporary storage.
    pub(in crate::rules) fn may_be_temporary(
        &self,
        value: Val,
        ty: TypeId,
        projections: &[Projection],
        all: &Procs,
    ) -> bool {
        if !self.meets_temporaries(all) {
            return false;
        }

        let Some(mut steps) = steps(projections) else {
            return false;
        };
        let types = &self.compiler.ty.types;
        let member = projections.iter().try_fold(ty, |ty, step| match step {
            Projection::Field(name) => types
                .struct_info(types.as_struct(ty)?)
                .fields
                .iter()
                .find(|field| field.name == Some(*name))
                .map(|field| field.ty),
            _ => None,
        });

        // What the member points at; a string or an array points at its elements.
        if member.is_some_and(|ty| self.is_descriptor(ty)) {
            steps.extend([Step::Field(Sym::intern("data")), Step::Deref]);
        } else if !projections.is_empty() {
            steps.push(Step::Deref);
        }

        self.possible((value, Some(ty), steps), Calls::Summarized, all)
            .iter()
            .any(|path| path.root == Root::Temporary)
    }

    /// Whether any call of the body may return temporary storage: most bodies have none, and need
    /// no search.
    fn meets_temporaries(&self, all: &Procs) -> bool {
        let returned = |value: Val, callee: ProcId, args: &[LifetimeArgument]| {
            all.get(&callee).is_some_and(|s| {
                !s.may_returns.is_empty()
                    || !s.may_return_fields.is_empty()
                    || (s.returns.values().map(|(path, _)| path))
                        .chain(s.return_fields.values())
                        .any(|path| {
                            self.allocation_root(&path.root, value, args) == Some(Root::Temporary)
                        })
            })
        };
        let meets = || {
            self.values.iter().any(|(&value, defs)| {
                defs.iter().any(|def| match def {
                    Def::Call(callee, args, _) => returned(value, *callee, args),
                    Def::Indirect(callee, args, _) => self
                        .targets
                        .get(self.body.procedure, *callee)
                        .procedures
                        .iter()
                        .any(|callee| returned(value, *callee, args)),
                    Def::Resize(callee, _) => (self.context.indirect.get(callee))
                        .is_some_and(|s| s.root() == Some(Root::Temporary)),
                    _ => false,
                })
            })
        };

        *self.meets_temporaries.get_or_init(meets)
    }

    /// Every parameter that `value` may have been worked out from.
    pub(super) fn potential(&self, value: Val, all: &Procs) -> HashSet<usize> {
        self.possible((value, None, Vec::new()), Calls::Arguments, all)
            .into_iter()
            .filter_map(|path| match path.root {
                Root::Parameter(formal) => Some(formal),
                _ => None,
            })
            .collect()
    }

    /// The type of what `place` holds, where it is known.
    pub(super) fn place_type(&self, place: usize) -> Option<TypeId> {
        let ((_, ty), projections) = &self.places.paths[place];

        (self.places.types.get(&place).copied()).or_else(|| projections.is_empty().then_some(*ty))
    }

    /// Whether `ty` is a string or an array that points at its elements.
    pub(super) fn is_descriptor(&self, ty: TypeId) -> bool {
        matches!(
            self.compiler.ty.types.kind(ty),
            TypeKind::String
                | TypeKind::Array {
                    kind: ArrayKind::View | ArrayKind::Resizable,
                    ..
                }
        )
    }

    /// Everything a call may do: `call_effects`, and what it may release through the arguments
    /// that have no certain origin.
    pub(in crate::rules) fn possible_effects(
        &self,
        event: &Event,
        all: &Procs,
    ) -> HashMap<Effect, Vec<super::Site>> {
        let mut effects: HashMap<_, _> = self.call_effects(event, all, false).into_iter().collect();

        if let Event::Call {
            args, ..
        }
        | Event::IndirectCall {
            args, ..
        } = event
        {
            let targets = self.call_targets(event).ordered().into_iter();
            let summaries = targets.filter_map(|callee| all.get(&callee).map(|s| &**s));

            for summary in summaries.chain(self.interface(event)) {
                for (effect, witness) in self.possible_releases(summary, args, all) {
                    effects.entry(effect).or_insert(witness);
                }
            }
        }

        effects
    }

    fn possible_releases(
        &self,
        summary: &Summary,
        args: &[LifetimeArgument],
        all: &Procs,
    ) -> Vec<(Effect, Vec<super::Site>)> {
        let mut out = Vec::new();

        for (effect, witness) in &summary.may {
            if !matches!(effect.kind, Kind::Free | Kind::Resize) {
                continue;
            }

            let Root::Parameter(formal) = effect.target.root else {
                continue;
            };
            let Some(arg) = args.iter().find(|a| a.formal == formal) else {
                continue;
            };
            let Some(actual) = value(arg) else {
                continue;
            };

            if self
                .substitute(&effect.target, args, all, &mut super::Seen::default(), 0)
                .is_some_and(|p| !matches!(p.root, Root::Local(_)))
            {
                continue;
            }

            let guard = if let Some((formal, expected)) = effect.guard {
                let Some(arg) = args.iter().find(|a| a.formal == formal) else {
                    continue;
                };
                let Some(guard) = self.mode_guard(arg, expected, all) else {
                    continue;
                };

                guard
            } else {
                None
            };
            let mut steps = effect.target.steps.clone();

            if effect.kind == Kind::Free
                && steps.is_empty()
                && self.compiler.ir_ty(arg.ty).is_none()
            {
                steps.push(Step::Storage);
            }

            for target in self.possible((actual, Some(arg.ty), steps), Calls::Summarized, all) {
                out.push((
                    Effect {
                        target,
                        guard,
                        kind: effect.kind,
                    },
                    witness.clone(),
                ));
            }
        }

        out
    }
}

impl Search<'_, '_> {
    fn push(&mut self, query: Query) {
        if self.seen.len() < MOST
            && query.2.len() <= super::MAX_PATH
            && self.seen.insert(query.clone())
        {
            self.pending.push(query);
        }
    }

    fn argument(&mut self, arg: &LifetimeArgument, steps: Vec<Step>) {
        if let Some(source) = value(arg) {
            self.push((source, Some(arg.ty), steps));
        }
    }

    fn definition(&mut self, (value, ty): (Val, Option<TypeId>), def: &Def<'_>, steps: &[Step]) {
        let behind = |first: Step| [&[first], steps].concat();

        match def {
            Def::Parameter(formal) => self.origin(Root::Parameter(*formal), steps),
            Def::Copy(source) => self.push((*source, ty, steps.to_vec())),
            // The first member of a struct has the struct's own address, so an aggregate goes by
            // the place that has its type.
            Def::Address(place)
                if ty.is_some_and(|ty| {
                    self.resolver.compiler.ir_ty(ty).is_none()
                        && self.resolver.place_type(*place).is_some_and(|of| of != ty)
                }) => {}
            Def::Address(place) => self.place(*place, steps),
            Def::Borrow(place) => self.place(*place, &behind(Step::Storage)),
            Def::Load(place, ty) if self.resolver.compiler.ty.types.is_pointer(*ty) => {
                self.place(*place, &behind(Step::Deref));
            }
            Def::Load(place, _) => self.place(*place, steps),
            Def::Call(_, args, _) | Def::Indirect(_, args, _) if self.calls == Calls::Arguments => {
                for arg in *args {
                    self.argument(arg, Vec::new());
                }
            }
            Def::Call(callee, args, index) => self.returned(value, *callee, args, *index, steps),
            Def::Indirect(callee, args, index) => {
                let resolver = self.resolver;
                let targets = resolver.targets.get(resolver.body.procedure, *callee);

                for target in targets.ordered() {
                    self.returned(value, target, args, *index, steps);
                }
            }
            Def::Resize(callee, args) => {
                if let Some(root) =
                    (self.resolver.context.indirect.get(callee)).and_then(|s| s.root())
                {
                    self.origin(root, steps);
                }

                if let Some(old) = args.get(3) {
                    self.argument(old, steps.to_vec());
                }
            }
        }
    }

    fn origin(&mut self, root: Root, steps: &[Step]) {
        if let Some(path) = Path::from(root).append(steps) {
            self.found.insert(path);
        }
    }

    /// What `callee` returns as `value`.
    fn returned(
        &mut self,
        value: Val,
        callee: ProcId,
        args: &[LifetimeArgument],
        index: usize,
        steps: &[Step],
    ) {
        let Some(summary) = self.all.get(&callee) else {
            return;
        };

        // A member that is returned with an origin of its own.
        let members = (summary.return_fields.iter())
            .filter(|((i, member), _)| *i == index && steps.starts_with(member))
            .map(|((_, member), path)| (path, &steps[member.len()..]));
        let mut origins: Vec<_> = members.collect();

        if origins.is_empty() {
            origins.extend(summary.returns.get(&index).map(|(path, _)| (path, steps)));
        }

        if summary.may_returns.contains(&index)
            || (summary.may_return_fields.iter())
                .any(|(i, member)| *i == index && steps.starts_with(member))
        {
            self.origin(Root::Temporary, &[]);
        }

        for (path, rest) in origins {
            // The path of a returned pointer is already what it points at, and that of an array
            // or a string may be.
            let rest = match (path.steps.last(), rest) {
                (_, [Step::Deref, rest @ ..])
                | (Some(Step::Storage), [Step::Field(_), Step::Deref, rest @ ..]) => rest,
                _ => rest,
            };

            if let Root::Parameter(formal) = path.root {
                if let Some(arg) = args.iter().find(|a| a.formal == formal)
                    && let Some(mut to) = self.resolver.argument_steps(path, arg)
                {
                    to.extend(rest);
                    self.argument(arg, to);
                }
            } else if let Some(root) = self.resolver.allocation_root(&path.root, value, args) {
                self.origin(root, &[&path.steps[..], rest].concat());
            }
        }
    }

    /// `steps` from the place `place`.
    fn place(&mut self, place: usize, steps: &[Step]) {
        let resolver = self.resolver;
        let ((root, ty), projections) = &resolver.places.paths[place];
        let Some(own) = self::steps(projections) else {
            return;
        };
        let path = [&own, steps].concat();
        let id = resolver.places.root_of(place);

        if let [Step::Deref, rest @ ..] = &path[..]
            && !own.is_empty()
        {
            // Behind a pointer, which `root` is, or is the variable of.
            self.push((*root, None, rest.to_vec()));
            self.stored(id, &path);

            return;
        }

        if let Some((formal, _)) = resolver.params.get(&id) {
            self.origin(Root::Parameter(*formal), &path);
        } else if !self.stored(id, &path) && resolver.owned.contains(&id) {
            self.origin(Root::Local(id), &path);
        }

        self.push((*root, Some(*ty), path));
    }

    /// Follows the pointers that are stored at the place `root` or in its members, where `path`
    /// goes through one. Whether it did: `path` then leads out of the place.
    fn stored(&mut self, root: usize, path: &[Step]) -> bool {
        let resolver = self.resolver;
        let whole = resolver.writes.contains_key(&root);
        let mut here = root;
        let mut rest = path.to_vec();
        let mut followed = false;

        while rest
            .iter()
            .any(|s| matches!(s, Step::Deref | Step::Storage))
        {
            let member = match rest[0] {
                Step::Deref => None,
                Step::Field(name) => Some(Projection::Field(name)),
                Step::Element(index) => Some(Projection::Element(index)),
                Step::Storage => {
                    // The elements of an array are behind its `data`.
                    rest.splice(..1, [Step::Field(Sym::intern("data")), Step::Deref]);
                    continue;
                }
            };

            let ty = resolver.place_type(here);
            // The pointer itself is stored here, or the string or the array that has it.
            let last = member.is_none()
                || matches!(rest[1..], [Step::Deref, ..])
                    && ty.is_some_and(|ty| resolver.is_descriptor(ty));

            // Of a variable that is stored to as a whole and in part, nothing here says which
            // came last. Only the last member counts besides the whole.
            if last || here == root || !whole {
                let to = &rest[usize::from(member.is_none())..];

                for source in resolver.writes.get(&here).into_iter().flatten() {
                    self.push((*source, ty, to.to_vec()));
                    followed = true;
                }
            }

            let Some(next) = member.and_then(|m| resolver.places.projected(here, m)) else {
                break;
            };

            here = next;
            rest.remove(0);
        }

        followed
    }
}

/// `projections` as the steps of a path, unless one is an element nobody can name.
pub(super) fn steps(projections: &[Projection]) -> Option<Vec<Step>> {
    projections
        .iter()
        .map(|projection| match projection {
            Projection::Field(name) => Some(Step::Field(*name)),
            Projection::Element(index) => Some(Step::Element(*index)),
            Projection::Deref => Some(Step::Deref),
            Projection::DynamicElement(_) => None,
        })
        .collect()
}
