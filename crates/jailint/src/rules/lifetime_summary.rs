//! Compilation-local, parameter-relative effects. Only checked instances enter the call
//! graph; SCCs are solved from callees upwards and recursion starts without guarantees.
use std::cell::RefCell;
use std::rc::Rc;

use jaic::fxhash::{HashMap, HashSet};
use jaic::ide::lifetimes::{
    LifetimeArgument, LifetimeBody, LifetimeEvent as Event, LifetimeOperand,
};
use jaic::ir::Val;
use jaic::sema::{Compiler, ProcId, procs::BodyState};
use jaic::source::Span;
use jaic::types::{ArrayKind, TypeId, TypeKind};

use super::lifetime_movement::{self, Mutation, Selector};
use super::lifetime_places::{Places, Projection};

mod address_arithmetic;
mod allocation_effects;
mod allocator_context;
mod allocator_storage;
mod allocators;
mod captures;
mod contracts;
mod elements;
mod execution;
pub(crate) use execution::retain as retain_compile_time_reach;
mod flow;
mod global_destinations;
mod indirect;
mod infer;
mod interfaces;
mod local_destinations;
mod nullable;
mod observable;
mod order;
mod ordering;
mod origins;
mod possible;
mod prepared;
mod reads;
mod releases;
mod retains;
mod return_fields;
mod return_may;
mod selected;
pub(in crate::rules) mod swap;
mod templates;
mod temporary;
#[cfg(test)]
mod tests;
mod writes;
use flow::{acyclic, guaranteed, returning_blocks, sccs};
pub(super) use ordering::Ordering;
pub(super) use prepared::Prepared;
pub(super) use reads::address_query;

const MAX_PATH: usize = 8;
const MAX_CHAIN: usize = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum Step {
    Field(jaic::intern::Sym),
    Deref,
    Storage,
    Element(i128),
}

/// A built-in descriptor's own backing storage, excluding its elements' resources.
pub(super) fn descriptor_storage(steps: &[Step]) -> bool {
    matches!(steps, [Step::Storage])
        || matches!(steps, [Step::Field(name), Step::Deref] if name.as_str() == "data")
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum Root {
    ScopedGlobal(jaic::ir::GlobalId, TypeId),
    Parameter(usize),
    Local(usize),
    Heap,
    CallerAllocator,
    AllocatorParameter(usize),
    Temporary,
    Watermark,
    Until(ProcId),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Path {
    pub root: Root,
    pub steps: Vec<Step>,
}

impl Path {
    fn append(mut self, steps: &[Step]) -> Option<Self> {
        if self.steps.len() + steps.len() > MAX_PATH {
            return None;
        }

        self.steps.extend_from_slice(steps);
        Some(self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Kind {
    Resize,
    Free,
    Write,
    Unknown,
    Advance,
    ResetTemporary,
    RestoreTemporary,
    StoreTemporary,
    /// The target field is left holding this parameter. Only `retains` uses it.
    Retain(usize),
    Mutation(Mutation),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Effect {
    pub target: Path,
    pub kind: Kind,
    pub guard: Option<(usize, u64)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Summary {
    pub memory: Option<jaic::ide::lifetimes::LifetimeMemoryEffects>,
    pub reads: HashSet<Path>,
    pub may_reads: HashSet<Path>,
    pub address_queries: HashSet<usize>,
    pub read_formals: HashSet<usize>,
    pub may_read_formals: HashSet<usize>,
    /// For each parameter some read goes through, the member chains read (`[socket]` for
    /// `p.socket`). A chain that is empty reads the whole pointee.
    pub read_members: HashMap<usize, HashSet<Vec<jaic::intern::Sym>>>,
    pub unknown_write: HashSet<usize>,
    pub escapes: HashSet<usize>,
    pub normal_return: Option<bool>,
    pub may: HashMap<Effect, Vec<Span>>,
    pub guaranteed: HashMap<Effect, Vec<Span>>,
    pub returns: HashMap<usize, (Path, Option<(usize, u64)>)>,
    pub may_returns: HashSet<usize>,
    pub may_return_fields: HashSet<(usize, Vec<Step>)>,
    pub return_fields: HashMap<(usize, Vec<Step>), Path>,
    pub allocations: HashMap<usize, (Path, Option<(usize, u64)>)>,
    pub changes_allocator: bool,
    pub observable: observable::Observable,
    pub pushes_context: bool,
    pub ordering: Option<Ordering>,
    pub rounded_address: Option<usize>,
    pub adjusted_returns: HashSet<usize>,
    pub allocation_effects: HashSet<(Root, Option<(usize, u64)>)>,
    pub elements: HashMap<usize, (Path, Selector)>,
    /// Fields of parameters that every normal return leaves holding another parameter.
    pub retains: HashMap<Path, usize>,
    /// Places of parameters this body writes on every path that returns normally.
    pub overwrites: HashSet<Path>,
    /// `(freed, written)` places of parameters where every write of `written` follows a free of
    /// `freed`: the call releases what the place held and then replaces it.
    pub free_then_write: HashSet<(Path, Path)>,
    /// The body writes no memory that outlives it (see `return_fields::writes_no_memory`), so a
    /// call to it leaves what the caller stored as it was.
    pub writes_no_memory: bool,
}

impl Summary {
    pub(super) fn preserves_address(&self, formal: usize) -> bool {
        !self.unknown_write.contains(&formal)
    }
}

#[derive(Default)]
pub(super) struct Summaries {
    pub compile_time_only: HashSet<ProcId>,
    pub frozen_returns: HashSet<ProcId>,
    pub call_sites: HashSet<Span>,
    pub allocators: allocators::Allocators,
    pub targets: super::lifetime_targets::Universe,
    pub procs: HashMap<ProcId, Summary>,
    pub sccs: usize,
    pub iterations: usize,
    /// What `Summaries::update` needs, for a build of the whole program.
    kept: Option<Box<Kept>>,
}

/// Whether a pass solves a component (callee-first group of procedures) again.
type Wanted<'w> = &'w dyn Fn(&[ProcId]) -> bool;

/// What a build of the whole program keeps for the next update.
struct Kept {
    /// `LifetimeBody::generation` of each procedure solved.
    generations: HashMap<ProcId, u64>,
    /// Caller to callees.
    graph: HashMap<ProcId, Vec<ProcId>>,
    /// Every summary after each pass but the last: normal return and definitions, writes,
    /// foreground reads, read queries.
    stages: Vec<HashMap<ProcId, Summary>>,
    /// `reads::needed` of the build.
    needed: HashSet<ProcId>,
    /// `records_made` when the generations were last found unchanged: while it stays so, no
    /// record changed (see `Summaries::unchanged`).
    checked: std::cell::Cell<u64>,
}

/// The build an update starts from.
struct Previous<'a> {
    /// The procedures solved again: the others keep what they had.
    dirty: &'a HashSet<ProcId>,
    kept: &'a Kept,
    /// The summaries as the build left them.
    last: &'a HashMap<ProcId, Summary>,
}

/// The procedure bodies whose record is that of the body the compile holds, or `None` when the
/// compile recorded no editor facts.
fn valid_bodies(compiler: &Compiler) -> Option<HashMap<ProcId, &LifetimeBody>> {
    let facts = compiler.ed.facts()?;

    Some(
        facts
            .lifetime_bodies
            .iter()
            .filter(|(id, body)| {
                let proc = &compiler.pr.procs[id.0 as usize];

                proc.body_state == BodyState::Done
                    && std::sync::Arc::ptr_eq(&proc.lit, &body.syntax)
            })
            .map(|(&id, body)| (id, body))
            .collect(),
    )
}

/// Caller to callees, among the procedures of `valid`.
fn call_graph(
    valid: &HashMap<ProcId, &LifetimeBody>,
    targets: &super::lifetime_targets::Universe,
) -> HashMap<ProcId, Vec<ProcId>> {
    valid
        .iter()
        .map(|(&id, body)| {
            (
                id,
                body.blocks
                    .iter()
                    .flat_map(|b| &b.events)
                    .flat_map(|e| indirect::edges(e, id, targets))
                    .filter(|p| valid.contains_key(p))
                    .collect(),
            )
        })
        .collect()
}

#[derive(Clone, Debug)]
enum Def<'a> {
    Load(usize, TypeId),
    Copy(Val),
    Address(usize),
    Borrow(usize),
    Parameter(usize),
    Call(ProcId, &'a [LifetimeArgument], usize),
    Resize(Val, &'a [LifetimeArgument]),
    Indirect(Val, &'a [LifetimeArgument], usize),
}

type FieldQuery = (Val, TypeId, Vec<Projection>);

pub(super) struct Resolver<'a> {
    pub places: Places,
    allocators: &'a allocators::Allocators,
    context: allocator_context::Context,
    allocation_mode: std::cell::Cell<bool>,
    return_mode: std::cell::Cell<bool>,
    return_definitions: std::cell::OnceCell<(HashSet<usize>, HashSet<usize>)>,
    may_field_origins: std::cell::RefCell<HashMap<FieldQuery, bool>>,
    field_origins: std::cell::RefCell<HashMap<FieldQuery, Path>>,
    observable_calls: observable::Calls<'a>,
    ordering_base: Option<Ordering>,
    rounded_address_base: Option<usize>,
    comparisons: std::cell::OnceCell<HashMap<Val, &'a jaic::ide::lifetimes::LifetimeComparison>>,
    return_cuts: std::cell::RefCell<HashMap<usize, bool>>,
    return_contracts: HashMap<usize, (Path, Option<(usize, u64)>)>,
    compiler: &'a Compiler,
    body: &'a LifetimeBody,
    core: std::rc::Rc<prepared::Core<'a>>,
    targets: &'a super::lifetime_targets::Universe,
}


fn value(arg: &LifetimeArgument) -> Option<Val> {
    match arg.operand {
        LifetimeOperand::Value(v) | LifetimeOperand::Place(v) => Some(v),
        LifetimeOperand::Other => None,
    }
}

impl Resolver<'_> {
    pub(super) fn value(&self, v: Val, summaries: &HashMap<ProcId, Summary>) -> Option<Path> {
        if self
            .return_guard(v, summaries, &mut HashSet::default())?
            .is_some()
        {
            return None;
        }

        self.trace(v, summaries, &mut HashSet::default(), 0)
    }

    fn potential(&self, input: Val) -> HashSet<usize> {
        fn place(r: &Resolver<'_>, p: usize, seen: &mut HashSet<Val>, out: &mut HashSet<usize>) {
            let (root, _) = &r.places.paths[p];
            let id = r.places.root_of(p);

            if let Some((formal, _)) = r.params.get(&id) {
                out.insert(*formal);
            }

            for &value in r.writes.get(&id).into_iter().flatten() {
                walk(r, value, seen, out);
            }

            walk(r, root.0, seen, out);
        }

        fn walk(r: &Resolver<'_>, value_: Val, seen: &mut HashSet<Val>, out: &mut HashSet<usize>) {
            if !seen.insert(value_) {
                return;
            }

            for def in r.values.get(&value_).into_iter().flatten() {
                match def {
                    Def::Parameter(formal) => {
                        out.insert(*formal);
                    }
                    Def::Load(p, _) => {
                        place(r, *p, seen, out);

                        for &v in r.writes.get(p).into_iter().flatten() {
                            walk(r, v, seen, out);
                        }
                    }
                    Def::Address(p) | Def::Borrow(p) => place(r, *p, seen, out),
                    Def::Copy(value) => walk(r, *value, seen, out),
                    Def::Call(_, args, _) | Def::Indirect(_, args, _) => {
                        for arg in *args {
                            if let Some(v) = value(arg) {
                                walk(r, v, seen, out);
                            }
                        }
                    }
                    Def::Resize(_, args) => {
                        if let Some(v) = args.get(3).and_then(value) {
                            walk(r, v, seen, out);
                        }
                    }
                }
            }
        }

        let mut out = HashSet::default();

        walk(self, input, &mut HashSet::default(), &mut out);
        out
    }

    pub(super) fn location(
        &self,
        p: usize,
        summaries: &HashMap<ProcId, Summary>,
        visiting: &mut HashSet<Val>,
        depth: usize,
    ) -> Option<Path> {
        if depth > 24 {
            return None;
        }

        let (root, projections) = &self.places.paths[p];
        let root_id = self.places.root_of(p);
        let parameter = self.params.contains_key(&root_id)
            || self
                .values
                .get(&root.0)
                .is_some_and(|defs| defs.iter().any(|d| matches!(d, Def::Parameter(_))));

        if !parameter
            && self.compiler.ir_ty(root.1).is_none()
            && self.values.get(&root.0).is_some_and(|defs| defs.iter().any(|d| matches!(d, Def::Load(_, ty) if self.compiler.ty.types.pointee(*ty) == Some(TypeId::VOID))))
            && let Some(path) = self.trace(root.0, summaries, &mut visiting.clone(), depth + 1)
            && let Root::Parameter(formal) = path.root
            && self
                .params
                .values()
                .any(|(n, ty)| *n == formal && self.compiler.ty.types.is_pointer(*ty))
        {
            let steps = projections
                .iter()
                .map(|p| match p {
                    Projection::Field(n) => Some(Step::Field(*n)),
                    Projection::Element(n) => Some(Step::Element(*n)),
                    Projection::Deref => Some(Step::Deref),
                    Projection::DynamicElement(_) => None,
                })
                .collect::<Option<Vec<_>>>()?;
            return path.append(&steps);
        }

        if !parameter
            && self.compiler.ir_ty(root.1).is_none()
            && !projections.is_empty()
            && let Some(path) =
                self.returned_field_origin(root.0, root.1, projections, summaries, depth + 1)
        {
            return Some(path);
        }

        let mut path;
        let mut rest = projections.as_slice();

        if rest.first() == Some(&Projection::Deref) {
            // A descriptor element Borrow uses this synthetic projection to mean storage.
            if matches!(
                self.compiler.ty.types.kind(root.1),
                TypeKind::Array { .. } | TypeKind::String
            ) {
                path = Path {
                    root: Root::Local(root_id),
                    steps: vec![Step::Storage],
                };
            } else if let Some([source]) = self.writes.get(&root_id).map(Vec::as_slice) {
                path = self.trace(*source, summaries, visiting, depth + 1)?;
            } else {
                path = self.trace(root.0, summaries, visiting, depth + 1)?;
            }

            rest = &rest[1..];
        } else if let Some((formal, ty)) = self.params.get(&root_id) {
            if self.compiler.ty.types.is_pointer(*ty) && !self.places.indirect.contains(&root_id) {
                return None;
            }

            path = Path {
                root: Root::Parameter(*formal),
                steps: Vec::new(),
            };
        } else {
            path = Path {
                root: Root::Local(root_id),
                steps: Vec::new(),
            };

            if self.compiler.ir_ty(root.1).is_none()
                && let Some(source) = self.return_source(root_id)
                && source != root.0
                && let Some(from) = self.trace(source, summaries, visiting, depth + 1)
                && (matches!(
                    from.root,
                    Root::Parameter(_)
                        | Root::Heap
                        | Root::CallerAllocator
                        | Root::AllocatorParameter(_)
                        | Root::Temporary
                        | Root::Watermark
                        | Root::Until(_)
                ) || matches!(
                    self.compiler.ty.types.kind(root.1),
                    TypeKind::Array {
                        kind: ArrayKind::View,
                        ..
                    } | TypeKind::String
                ) && from.steps.contains(&Step::Storage))
            {
                path = from;
            }

            for def in self.values.get(&root.0).into_iter().flatten() {
                match def {
                    Def::Copy(source) => {
                        path = self.trace(*source, summaries, visiting, depth + 1)?;
                        break;
                    }
                    Def::Borrow(region) => {
                        path = self
                            .location(*region, summaries, visiting, depth + 1)?
                            .append(&[Step::Storage])?;
                        break;
                    }
                    _ => {}
                }

                if let Def::Load(place, ty) = def
                    && self.compiler.ty.types.pointee(*ty) == Some(root.1)
                    && let Some([source]) = self.writes.get(place).map(Vec::as_slice)
                {
                    path = self.trace(*source, summaries, visiting, depth + 1)?;
                    break;
                }
            }
        }

        for projection in rest {
            path = path.append(&[match projection {
                Projection::Field(n) => Step::Field(*n),
                Projection::Element(i) => Step::Element(*i),
                Projection::DynamicElement(_) => return None,
                Projection::Deref => Step::Deref,
            }])?;
        }

        Some(path)
    }

    fn argument_trace(
        &self,
        arg: &LifetimeArgument,
        all: &HashMap<ProcId, Summary>,
        visiting: &mut HashSet<Val>,
        depth: usize,
    ) -> Option<Path> {
        let v = value(arg)?;

        // Offset-zero aggregate fields share the base pointer's SSA value. The typed
        // place identifies the descriptor being passed, rather than its containing object.
        if self.compiler.ir_ty(arg.ty).is_none()
            && let Some(p) = self.places.existing(v, arg.ty)
            && !self.places.paths[p].1.is_empty()
        {
            return self.location(p, all, visiting, depth + 1);
        }

        if let Some(p) = self.stored_address(v, &mut HashSet::default()) {
            return self.location(p, all, visiting, depth + 1);
        }

        if let Some(target) = self.compiler.ty.types.pointee(arg.ty) {
            let mut selected = None;

            for def in self.values.get(&v).into_iter().flatten() {
                if let Def::Address(p) = def
                    && self.places.types.get(p) == Some(&target)
                {
                    let path = self.location(*p, all, visiting, depth + 1)?;

                    if selected.as_ref().is_some_and(|old| old != &path) {
                        return None;
                    }

                    selected = Some(path);
                }
            }

            if selected.is_some() {
                return selected;
            }
        }

        self.trace(v, all, visiting, depth + 1)
    }

    fn substitute(
        &self,
        path: &Path,
        args: &[LifetimeArgument],
        summaries: &HashMap<ProcId, Summary>,
        visiting: &mut HashSet<Val>,
        depth: usize,
    ) -> Option<Path> {
        let Root::Parameter(formal) = path.root else {
            return matches!(
                path.root,
                Root::ScopedGlobal(..)
                    | Root::Heap
                    | Root::CallerAllocator
                    | Root::AllocatorParameter(_)
                    | Root::Temporary
                    | Root::Watermark
                    | Root::Until(_)
            )
            .then(|| path.clone());
        };
        let arg = args.iter().find(|a| a.formal == formal)?;
        let mut steps = path.steps.clone();

        if steps.iter().any(|s| matches!(s, Step::Field(_)))
            && let Some((viewed, held)) = self.reinterpreted(arg)
        {
            steps = self.same_bytes(&steps, viewed, held)?;
        }

        self.argument_trace(arg, summaries, visiting, depth + 1)?
            .append(&steps)
    }

    /// The member of `held` that occupies the same bytes, with the same type, as the first
    /// member of `steps` does in `viewed`; the later steps then continue from that member.
    fn same_bytes(&self, steps: &[Step], viewed: TypeId, held: TypeId) -> Option<Vec<Step>> {
        let types = &self.compiler.ty.types;
        let (Some(Step::Field(name)), TypeKind::Struct(viewed), TypeKind::Struct(held)) =
            (steps.first(), types.kind(viewed), types.kind(held))
        else {
            return None;
        };
        let member = types
            .struct_info(*viewed)
            .fields
            .iter()
            .find(|f| f.name == Some(*name) && !f.overlay)?;
        let twin = types
            .struct_info(*held)
            .fields
            .iter()
            .filter(|f| f.offset == member.offset && f.ty == member.ty && !f.overlay)
            .collect::<Vec<_>>();
        let [twin] = twin.as_slice() else {
            return None;
        };
        let mut steps = steps.to_vec();

        steps[0] = Step::Field(twin.name?);
        Some(steps)
    }

    /// The struct types an argument is viewed through and actually holds, when they differ, as in
    /// `get(cast(*B) *a)`. Member names of the formal's type then name other bytes than the
    /// same names on the actual object.
    fn reinterpreted(&self, arg: &LifetimeArgument) -> Option<(TypeId, TypeId)> {
        let types = &self.compiler.ty.types;
        let (Some(v), Some(viewed)) = (value(arg), types.pointee(arg.ty)) else {
            return None;
        };
        let p = self.stored_address(v, &mut HashSet::default())?;
        let held = self.places.types.get(&p).copied().or_else(|| {
            self.places.paths[p]
                .1
                .is_empty()
                .then_some(self.places.paths[p].0.1)
        })?;

        (held != viewed
            && matches!(types.kind(held), TypeKind::Struct(_))
            && matches!(types.kind(viewed), TypeKind::Struct(_)))
        .then_some((viewed, held))
    }

    pub(super) fn effects(
        &self,
        callee: ProcId,
        args: &[LifetimeArgument],
        all: &HashMap<ProcId, Summary>,
        guaranteed: bool,
    ) -> Vec<(Effect, Vec<Span>)> {
        if reads::address_query(self.compiler, callee, args) {
            return Vec::new();
        }

        let Some(summary) = all.get(&callee) else {
            return Vec::new();
        };
        self.summary_effects(summary, args, all, guaranteed)
    }

    fn summary_effects(
        &self,
        summary: &Summary,
        args: &[LifetimeArgument],
        all: &HashMap<ProcId, Summary>,
        guaranteed: bool,
    ) -> Vec<(Effect, Vec<Span>)> {
        let map = if guaranteed {
            &summary.guaranteed
        } else {
            &summary.may
        };
        let mut result: Vec<_> = map
            .iter()
            .filter_map(|(effect, chain)| {
                let mut guard = None;

                if let Some((formal, constant)) = effect.guard {
                    let arg = args.iter().find(|a| a.formal == formal)?;

                    if let Some(actual) = arg.constant {
                        if actual != constant {
                            return None;
                        }
                    } else {
                        let path = self.value(value(arg)?, all)?;
                        let Root::Parameter(formal) = path.root else {
                            return None;
                        };

                        if !path.steps.is_empty() {
                            return None;
                        }

                        guard = Some((formal, constant));
                    }
                }

                let mut target =
                    self.substitute(&effect.target, args, all, &mut HashSet::default(), 0)?;

                if effect.kind == Kind::Free
                    && effect.target.steps.is_empty()
                    && let Root::Parameter(formal) = effect.target.root
                    && let Some(arg) = args.iter().find(|a| a.formal == formal)
                    && self.compiler.ir_ty(arg.ty).is_none()
                {
                    target = target.append(&[Step::Storage])?;
                }

                Some((
                    Effect {
                        target,
                        guard,
                        kind: match effect.kind {
                            Kind::Mutation(mut m) => {
                                let rebase = |s| self.selector_actual(s, args, all);

                                m.first = rebase(m.first);
                                m.second = rebase(m.second);
                                Kind::Mutation(m)
                            }
                            other => other,
                        },
                    },
                    chain.clone(),
                ))
            })
            .collect();

        if !guaranteed {
            result.extend(self.possible_effects(summary, args, all));
        }

        result
    }

    fn allocator(&self, args: &[LifetimeArgument], all: &HashMap<ProcId, Summary>) -> Vec<Effect> {
        let Some(mode) = args.first() else {
            return Vec::new();
        };

        [(1, Kind::Resize, 3), (2, Kind::Free, 3), (8, Kind::Free, 4)]
            .into_iter()
            .filter_map(|(constant, kind, memory)| {
                let guard = if let Some(actual) = mode.constant {
                    if actual != constant {
                        return None;
                    }

                    None
                } else {
                    let path = self.value(value(mode)?, all)?;
                    let Root::Parameter(formal) = path.root else {
                        return None;
                    };

                    if !path.steps.is_empty() {
                        return None;
                    }

                    Some((formal, constant))
                };
                let memory = args
                    .get(memory)
                    .and_then(value)
                    .and_then(|v| self.value(v, all))?;

                Some(Effect {
                    target: memory.clone(),
                    kind,
                    guard,
                })
            })
            .collect()
    }

    pub(super) fn materialize(&mut self, path: &Path) -> Option<usize> {
        self.materialize_region(path, false)
    }

    pub(super) fn materialize_storage(&mut self, path: &Path) -> Option<usize> {
        self.materialize_region(path, true)
    }

    fn materialize_region(&mut self, path: &Path, contents: bool) -> Option<usize> {
        let mut p = match path.root {
            Root::Local(p) => p,
            Root::Parameter(formal) => {
                let (&place, &(_, ty)) = self.params.iter().find(|(_, (n, _))| *n == formal)?;

                if let Some(target) = self.compiler.ty.types.pointee(ty) {
                    let incoming = self.values.iter().find_map(|(v, defs)| {
                        defs.iter()
                            .any(|d| matches!(d, Def::Parameter(n) if *n == formal))
                            .then_some(*v)
                    })?;
                    let root = self.places.place(incoming, ty);
                    let p = self.places.project(root, Projection::Deref);

                    self.places.types.insert(p, target);
                    p
                } else {
                    place
                }
            }
            _ => return None,
        };
        let mut owner = None;

        for step in &path.steps {
            match step {
                Step::Storage => {
                    owner = Some(p);
                    let element = self.places.types.get(&p).and_then(|&ty| {
                        match self.compiler.ty.types.kind(ty) {
                            TypeKind::Array {
                                elem, ..
                            } => Some(*elem),
                            TypeKind::String => Some(TypeId::U8),
                            _ => None,
                        }
                    });

                    if contents {
                        p = self.places.project(p, Projection::Deref);

                        if let Some(ty) = element {
                            self.places.types.insert(p, ty);
                        }
                    }
                }
                Step::Deref => {
                    owner = Some(self.places.data.get(&p).map_or(p, |(parent, _)| *parent));
                    p = self.places.project(p, Projection::Deref);
                }
                Step::Field(name) => {
                    if contents {
                        // A field beyond a dereference owns its own resource value.
                        owner = None;
                    }

                    let parent = p;

                    p = self.places.project(p, Projection::Field(*name));

                    if let Some(&ty) = self.places.types.get(&parent) {
                        let field_ty = match self.compiler.ty.types.kind(ty) {
                            TypeKind::Struct(st) => self
                                .compiler
                                .ty
                                .types
                                .struct_info(*st)
                                .fields
                                .iter()
                                .find(|f| f.name == Some(*name))
                                .map(|f| f.ty),
                            _ => None,
                        };

                        if let Some(ty) = field_ty {
                            self.places.types.insert(p, ty);
                        }

                        if name.as_str() == "data"
                            && matches!(
                                self.compiler.ty.types.kind(ty),
                                TypeKind::Array {
                                    kind: ArrayKind::Resizable | ArrayKind::View,
                                    ..
                                } | TypeKind::String
                            )
                        {
                            self.places.data.insert(p, (parent, Span::NONE));
                        }
                    }
                }
                Step::Element(index) => {
                    owner = Some(p);
                    p = self.places.project(p, Projection::Element(*index));
                }
            }
        }

        owner.or(Some(p))
    }
}

struct Writes {
    effects: Vec<(Effect, Vec<Span>)>,
    unknown: HashSet<usize>,
    escapes: HashSet<usize>,
    retains: HashMap<Path, usize>,
    /// Places written on every path that returns normally.
    overwrites: HashSet<Path>,
    /// See [`Summary::free_then_write`].
    free_then_write: HashSet<(Path, Path)>,
}

fn insert(map: &mut HashMap<Effect, Vec<Span>>, effect: Effect, chain: Vec<Span>) -> bool {
    // Unknown reaches everything below its target; a parent write already forgets all
    // descendant places. Retain an antichain instead of enumerating redundant recursive
    // field paths. Allocation-specific resize/free effects deliberately do not use this.
    let covers = |a: &Effect, b: &Effect| {
        a.kind == b.kind
            && (a.guard.is_none() || a.guard == b.guard)
            && a.target.root == b.target.root
            && b.target.steps.starts_with(&a.target.steps)
    };

    if matches!(effect.kind, Kind::Unknown | Kind::Write) {
        if map.keys().any(|old| *old != effect && covers(old, &effect)) {
            return false;
        }

        map.retain(|old, _| *old == effect || !covers(&effect, old));
    }

    let prefer = map.get(&effect).is_none_or(|old| chain.len() < old.len());

    if prefer {
        map.insert(effect, chain);
    }

    prefer
}

fn chain(site: Span, rest: &[Span]) -> Vec<Span> {
    let mut result = vec![site];

    result.extend(rest.iter().copied().filter(|span| *span != site));

    if result.len() > MAX_CHAIN {
        // Preserve both ends, truncating only the middle of a long inferred chain.
        let tail = result.split_off(result.len() - 3);

        result.truncate(3);
        result.push(Span::NONE);
        result.extend(tail);
    }

    result
}

impl Effect {
    fn exported(&self) -> bool {
        matches!(self.target.root, Root::Parameter(_))
            || (self.kind == Kind::StoreTemporary
                && matches!(self.target.root, Root::ScopedGlobal(..)))
            || (self.kind == Kind::ResetTemporary && self.target.root == Root::Temporary)
            || (self.kind == Kind::Advance && matches!(self.target.root, Root::Until(_)))
    }
}

thread_local! {
    static BUILT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Whether `proc` is the program's entry point: the procedure named by `entry_point_name`
/// (`main`) in the main module, or in `entry_module`, the module whose program the lint checks
/// when the linted file is not part of the main one.
pub(crate) fn is_entry_point(
    compiler: &Compiler,
    proc: &jaic::sema::procs::ProcInfo,
    entry_module: Option<jaic::sema::ModuleId>,
) -> bool {
    proc.name.as_str() == compiler.options.entry_point
        && [compiler.ns.main_module, entry_module]
            .contains(&Some(compiler.ns.scopes[proc.scope.0 as usize].module))
}

/// How many times this thread built the lifetime summaries of a program (see
/// [`crate::summaries_built`]).
pub(crate) fn built() -> u64 {
    BUILT.get()
}

/// The lifetime summaries of one compile, the costly part of a lint pass, built when a rule
/// first needs them. Give every pass over a compile the same value (clones share) and the
/// summaries are built once: they cover the whole program, so they answer for any file of it.
/// They are built again when the program's procedures changed since, as lowering library
/// bodies adds some; for the whole program, when a body was checked again
/// (`Compiler::ide_replace_body`) or its file rebased (see [`ProgramSummaries::moved`]), only
/// the summaries that can have changed are (`Summaries::update`).
#[derive(Clone)]
pub struct ProgramSummaries(Rc<Shared>);

struct Shared {
    /// Cover only the files of the pass that builds them: cheaper for a pass that runs once.
    whole: bool,
    held: RefCell<Option<(Built, Rc<Summaries>)>>,
    /// The files whose spans moved since the held summaries were built.
    moved: RefCell<HashSet<jaic::source::FileId>>,
}

/// What the summaries held were built from.
#[derive(PartialEq)]
struct Built {
    procedures: usize,
    entry_module: Option<jaic::sema::ModuleId>,
}

impl ProgramSummaries {
    /// Summaries for the whole program, to share between passes.
    pub fn new() -> Self {
        Self(Rc::new(Shared {
            whole: true,
            held: RefCell::default(),
            moved: RefCell::default(),
        }))
    }

    /// Summaries for one pass over `files` only; not for sharing with a pass over others.
    pub(crate) fn for_one_pass() -> Self {
        Self(Rc::new(Shared {
            whole: false,
            held: RefCell::default(),
            moved: RefCell::default(),
        }))
    }

    /// The spans of `file` moved (`Compiler::ide_rebase_file`): the summaries of its
    /// procedures, which hold spans, are solved again at the next `get`.
    pub fn moved(&self, file: jaic::source::FileId) {
        self.0.moved.borrow_mut().insert(file);
    }

    /// The summaries of `compiler`'s program, built now unless held, or updated from those
    /// held. A build that an interrupt cut short is returned to the pass that will be
    /// discarded, but not held.
    pub(super) fn get(
        &self,
        compiler: &Compiler,
        files: &HashSet<jaic::source::FileId>,
        entry_module: Option<jaic::sema::ModuleId>,
    ) -> Rc<Summaries> {
        let now = Built {
            procedures: compiler.pr.procs.len(),
            entry_module,
        };

        let moved = self.0.moved.borrow().clone();
        let updated = match &*self.0.held.borrow() {
            Some((built, held)) if *built == now && held.unchanged(compiler, &moved) => {
                return held.clone();
            }
            Some((built, held)) if built.entry_module == entry_module => {
                held.update(compiler, entry_module, &moved)
            }
            _ => None,
        };

        // An update solves what a build would: checked in every debug run that updates.
        #[cfg(debug_assertions)]
        if let Some(updated) = &updated
            && !jaic::interrupt::fired()
        {
            let built = Summaries::build_for(compiler, &HashSet::default(), entry_module);

            if !jaic::interrupt::fired() {
                assert!(
                    updated.procs == built.procs
                        && updated.compile_time_only == built.compile_time_only
                        && updated.frozen_returns == built.frozen_returns,
                    "updated lifetime summaries differ from a build: {:?}",
                    built
                        .procs
                        .iter()
                        .filter(|(id, s)| updated.procs.get(id) != Some(s))
                        .map(|(id, _)| compiler.pr.procs[id.0 as usize].name.as_str())
                        .collect::<Vec<_>>()
                );
            }
        }

        let built = Rc::new(updated.unwrap_or_else(|| {
            let none = HashSet::default();

            Summaries::build_for(
                compiler,
                if self.0.whole {
                    &none
                } else {
                    files
                },
                entry_module,
            )
        }));

        if !jaic::interrupt::fired() {
            *self.0.held.borrow_mut() = Some((now, built.clone()));
            self.0.moved.borrow_mut().clear();
        }

        built
    }

    /// The summaries if a rule already built them.
    pub(super) fn built(&self) -> Option<Rc<Summaries>> {
        self.0.held.borrow().as_ref().map(|(_, held)| held.clone())
    }
}

impl Default for ProgramSummaries {
    fn default() -> Self {
        Self::new()
    }
}

impl Summaries {
    #[cfg(test)]
    pub(super) fn build(compiler: &Compiler) -> Self {
        Self::build_for(compiler, &HashSet::default(), None)
    }

    pub(super) fn build_for(
        compiler: &Compiler,
        files: &HashSet<jaic::source::FileId>,
        entry_module: Option<jaic::sema::ModuleId>,
    ) -> Self {
        BUILT.set(BUILT.get() + 1);
        let Some(mut valid) = valid_bodies(compiler) else {
            return Self::default();
        };
        let allocators = allocators::Allocators::build(compiler, &valid);
        let needed = selected::retain(compiler, &mut valid, files);
        let mut all = contracts::seed(compiler, &valid, needed.as_ref());

        all.allocators = allocators;
        all.program_wide(compiler, &valid, entry_module);
        // A build for a few files is not updated after an edit (`update`); one for the whole
        // program keeps what an update needs.
        let keep = files.is_empty();

        all.solve(compiler, &valid, None, keep);
        all
    }

    /// Whether nothing the summaries were built from changed: always, for a build that kept
    /// nothing (see `update`).
    fn unchanged(&self, compiler: &Compiler, moved: &HashSet<jaic::source::FileId>) -> bool {
        let Some(kept) = &self.kept else {
            return true;
        };

        if !moved.is_empty() {
            return false;
        }

        // Asked once per call a rule looks at: compare the records only after some were made.
        let made = jaic::ide::lifetimes::records_made();

        if kept.checked.get() == made {
            return true;
        }

        let unchanged = valid_bodies(compiler).is_some_and(|valid| {
            valid.len() == kept.generations.len()
                && valid
                    .iter()
                    .all(|(id, body)| kept.generations.get(id) == Some(&body.generation))
        });

        if unchanged {
            kept.checked.set(made);
        }

        unchanged
    }

    /// The summaries after the program changed in a few bodies: those of procedures that
    /// cannot have changed are taken from `self`, the others solved again. A procedure's
    /// summary depends on its body, on what the program-wide tables say about it, and on its
    /// callees' summaries; every pass works callee-first. So the procedures to solve again are
    /// those whose body record changed (`LifetimeBody::generation`) or moved (a file in
    /// `moved`), whose program-wide facts changed, and every caller of one, directly or not.
    /// `None` when `self` kept nothing to update from, or the allocators changed (a
    /// program-wide input every summary reads): build again.
    pub(super) fn update(
        &self,
        compiler: &Compiler,
        entry_module: Option<jaic::sema::ModuleId>,
        moved: &HashSet<jaic::source::FileId>,
    ) -> Option<Self> {
        let kept = self.kept.as_deref()?;
        let valid = valid_bodies(compiler)?;
        let allocators = allocators::Allocators::build(compiler, &valid);

        if allocators != self.allocators {
            return None;
        }

        BUILT.set(BUILT.get() + 1);
        let mut all = contracts::seed(compiler, &valid, None);

        all.allocators = allocators;
        all.program_wide(compiler, &valid, entry_module);
        let mut roots: Vec<ProcId> = self.targets.differences(&all.targets)?;

        roots.extend(valid.iter().filter_map(|(&id, body)| {
            (kept.generations.get(&id) != Some(&body.generation)
                || moved.contains(&body.syntax.header.span.file))
            .then_some(id)
        }));
        roots.extend(kept.generations.keys().filter(|id| !valid.contains_key(id)));
        roots.extend(
            self.compile_time_only
                .symmetric_difference(&all.compile_time_only)
                .chain(
                    self.frozen_returns
                        .symmetric_difference(&all.frozen_returns),
                ),
        );
        let graph = call_graph(&valid, &all.targets);
        let mut callers: HashMap<ProcId, Vec<ProcId>> = HashMap::default();

        for (&caller, callees) in graph.iter().chain(&kept.graph) {
            for &callee in callees {
                callers.entry(callee).or_default().push(caller);
            }
        }

        let mut dirty = HashSet::default();

        while let Some(id) = roots.pop() {
            if dirty.insert(id) {
                roots.extend(callers.get(&id).into_iter().flatten());
            }
        }

        all.solve(
            compiler,
            &valid,
            Some(Previous {
                dirty: &dirty,
                kept,
                last: &self.procs,
            }),
            true,
        );
        Some(all)
    }

    /// The tables every summary reads: call sites, value targets, compile-time-only
    /// procedures.
    fn program_wide(
        &mut self,
        compiler: &Compiler,
        valid: &HashMap<ProcId, &LifetimeBody>,
        entry_module: Option<jaic::sema::ModuleId>,
    ) {
        self.call_sites = valid
            .values()
            .flat_map(|body| &body.blocks)
            .flat_map(|block| &block.events)
            .filter_map(|event| match event {
                Event::Call {
                    span, ..
                }
                | Event::IndirectCall {
                    span, ..
                } => Some(*span),
                _ => None,
            })
            .collect();
        self.targets = super::lifetime_targets::Universe::build(compiler, valid, entry_module);
        (self.compile_time_only, self.frozen_returns) =
            execution::compile_time_only(compiler, &self.targets, entry_module);
    }

    /// Run every pass over the procedures of `valid`, callees first. With `previous`, only the
    /// components with a procedure in `previous.dirty` are solved: before each pass, the other
    /// procedures get the summary they had after that pass last time, which is what a caller
    /// solved in the pass would have read in a full build. `keep` keeps those per-pass
    /// summaries for the next update.
    fn solve(
        &mut self,
        compiler: &Compiler,
        valid: &HashMap<ProcId, &LifetimeBody>,
        previous: Option<Previous<'_>>,
        keep: bool,
    ) {
        let started = jaic::platform::Stopwatch::start();
        // Records made after this are compared at the next `unchanged`.
        let made = jaic::ide::lifetimes::records_made();
        let graph = call_graph(valid, &self.targets);
        let mut ids: Vec<_> = valid.keys().copied().collect();

        ids.sort_by_key(|id| id.0);
        let mut cache = prepared::Cache::default();
        let components = sccs(&ids, &graph);
        let dirty = previous.as_ref().map(|p| p.dirty);
        let wanted =
            |component: &[ProcId]| dirty.is_none_or(|d| component.iter().any(|p| d.contains(p)));
        let mut stages: Vec<HashMap<ProcId, Summary>> = Vec::new();
        let finish = |all: &mut Self, stage: usize, stages: &mut Vec<HashMap<ProcId, Summary>>| {
            if keep {
                stages.push(all.procs.clone());
            }

            // The next pass reads the others as they were after it last time.
            if let Some(previous) = &previous
                && let Some(next) = previous.kept.stages.get(stage + 1)
            {
                all.restore(valid, previous.dirty, next);
            }
        };

        self.sccs = components.len();

        if let Some(previous) = &previous {
            self.restore(valid, previous.dirty, &previous.kept.stages[0]);
        }

        for component in components.iter().filter(|c| wanted(c)) {
            if jaic::interrupt::should_stop() {
                *self = Self::default();
                return;
            }

            self.solve_component(compiler, valid, &graph, &mut cache, component);
        }

        finish(self, 0, &mut stages);

        if jacket_config::env::LIFETIME_STATS.is_set() {
            eprintln!("lifetime-summary-writes-begin bodies={}", valid.len());
        }

        self.propagate_writes(&mut cache, compiler, valid, &components, &graph, &wanted);

        if jaic::interrupt::fired() {
            *self = Self::default();
            return;
        }

        if jacket_config::env::LIFETIME_STATS.is_set() {
            eprintln!("lifetime-summary-writes-end");
        }

        finish(self, 1, &mut stages);
        reads::foreground::solve(
            &mut cache,
            compiler,
            valid,
            &graph,
            self,
            &components,
            &wanted,
        );
        finish(self, 2, &mut stages);
        reads::solve_queries(
            &mut cache,
            compiler,
            valid,
            &graph,
            self,
            &components,
            &wanted,
        );

        if keep {
            stages.push(self.procs.clone());
        }

        // Read summaries are solved for the procedures `reads::needed` names, callees
        // included. One that joins the set is solved; one that leaves it has none.
        let needed = reads::needed(compiler, valid, self, &graph);
        let read_dirty: Option<HashSet<ProcId>> = previous.as_ref().map(|previous| {
            let mut read_dirty = previous.dirty.clone();

            read_dirty.extend(needed.difference(&previous.kept.needed));

            for &id in valid.keys().filter(|id| !read_dirty.contains(id)) {
                let last = if needed.contains(&id) {
                    &previous.last[&id]
                } else {
                    &previous.kept.stages[3][&id]
                };

                self.procs.insert(id, last.clone());
            }

            read_dirty
        });
        let wanted_reads = |component: &[ProcId]| {
            read_dirty
                .as_ref()
                .is_none_or(|d| component.iter().any(|p| d.contains(p)))
        };
        let read_summaries = reads::solve(
            &mut cache,
            compiler,
            valid,
            &graph,
            self,
            &needed,
            &wanted_reads,
        );

        if keep && !jaic::interrupt::fired() {
            self.kept = Some(Box::new(Kept {
                checked: std::cell::Cell::new(made),
                generations: valid
                    .iter()
                    .map(|(&id, body)| (id, body.generation))
                    .collect(),
                graph,
                stages,
                needed,
            }));
        }

        if jacket_config::env::LIFETIME_STATS.is_set() {
            eprintln!(
                "lifetime-summary-stats bodies={} sccs={} iterations={} may={} guaranteed={} read_summaries={} wall_ms={:.3}",
                valid.len(),
                self.sccs,
                self.iterations,
                self.procs.values().map(|s| s.may.len()).sum::<usize>(),
                self.procs
                    .values()
                    .map(|s| s.guaranteed.len())
                    .sum::<usize>(),
                read_summaries,
                started.elapsed().as_secs_f64() * 1000.0
            );
        }
    }

    /// The procedures of `valid` outside `dirty` take their summaries from `stage`.
    fn restore(
        &mut self,
        valid: &HashMap<ProcId, &LifetimeBody>,
        dirty: &HashSet<ProcId>,
        stage: &HashMap<ProcId, Summary>,
    ) {
        for &id in valid.keys().filter(|id| !dirty.contains(id)) {
            self.procs.insert(id, stage[&id].clone());
        }
    }

    /// Normal-return reachability, then the body definitions, of one component, iterated to a
    /// fixed point when it is recursive.
    fn solve_component<'a>(
        &mut self,
        compiler: &'a Compiler,
        valid: &HashMap<ProcId, &'a LifetimeBody>,
        graph: &HashMap<ProcId, Vec<ProcId>>,
        cache: &mut prepared::Cache<'a>,
        component: &[ProcId],
    ) {
        let all = self;
        let once = acyclic(component, graph);

        if jacket_config::env::LIFETIME_STATS.is_set()
            && (component.len() > 1 || graph[&component[0]].contains(&component[0]))
        {
            eprintln!(
                "lifetime-summary-scc {:?}",
                component
                    .iter()
                    .map(|p| (p.0, compiler.pr.procs[p.0 as usize].name.as_str()))
                    .collect::<Vec<_>>()
            );
        }

        // Least fixed point for normal-return reachability, before guarantees. A
        // recursive cycle with no returning base must not make later caller uses live.
        loop {
            let mut changed = false;

            for id in component {
                if jaic::interrupt::should_stop() {
                    return;
                }

                if all.procs[id].normal_return == Some(false)
                    && !returning_blocks(valid[id], &all.procs, &all.targets).is_empty()
                {
                    all.procs.get_mut(id).unwrap().normal_return = Some(true);
                    changed = true;
                }
            }

            if !changed || once {
                break;
            }
        }

        // Body definitions are fixed once normal-return reachability settles.
        let mut resolvers = HashMap::default();

        loop {
            let mut changed = false;

            for id in component {
                if jaic::interrupt::should_stop() {
                    return;
                }

                all.iterations += 1;
                let resolver = resolvers.entry(*id).or_insert_with(|| {
                    Resolver::cached(
                        cache,
                        compiler,
                        *id,
                        valid[id],
                        &all.procs,
                        &all.targets,
                        &all.allocators,
                    )
                });
                let next = resolver.infer(&all.procs[id], &all.procs);

                if next != all.procs[id] {
                    all.procs.insert(*id, next);
                    changed = true;
                }
            }

            if !changed || once {
                break;
            }
        }
    }
}
