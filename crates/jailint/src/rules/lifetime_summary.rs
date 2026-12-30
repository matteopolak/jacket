//! Compilation-local, parameter-relative effects. Only checked instances enter the call
//! graph; SCCs are solved from callees upwards and recursion starts without guarantees.

use std::sync::Arc;

use jaic::fxhash::{HashMap, HashSet};
use jaic::ide::lifetimes::{
    LifetimeArgument, LifetimeBody, LifetimeEvent as Event, LifetimeOperand,
};
use jaic::ir::Val;
use jaic::sema::{Compiler, ProcId};
use jaic::source::Span;
use jaic::types::{ArrayKind, TypeId, TypeKind};

use super::lifetime_movement::{self, Mutation, Selector};
use super::lifetime_places::{Places, Projection};

/// A `[] T` converted to a `[..] T`: the array borrows the elements and owns nothing.
pub(super) fn borrows_view(compiler: &Compiler, from: TypeId, to: TypeId) -> bool {
    let kind = |ty| match compiler.ty.types.kind(ty) {
        TypeKind::Array {
            kind, ..
        } => Some(*kind),
        _ => None,
    };

    matches!(kind(from), Some(ArrayKind::View)) && matches!(kind(to), Some(ArrayKind::Resizable))
}

mod address_arithmetic;
mod allocation_effects;
mod allocator_context;
mod allocator_storage;
mod allocators;
mod captures;
mod chains;
use chains::{chain, insert};
mod contracts;
mod elements;
mod execution;
pub(crate) use execution::retain as retain_compile_time_reach;
mod seen;
mod substitute;
pub(crate) use seen::Seen;
mod flow;
mod global_destinations;
mod indirect;
mod infer;
mod interfaces;
mod keeps;
mod local_destinations;
mod nullable;
mod observable;
mod order;
mod ordering;
mod origins;
mod possible;
mod prepared;
mod program;
mod reads;
mod releases;
mod retains;
mod return_fields;
mod return_may;
mod selected;
mod solve;
pub(in crate::rules) mod swap;
mod templates;
mod temporary;
#[cfg(test)]
mod tests;
mod writes;

use flow::{BlockEffects, guaranteed, returning_blocks, sccs};
pub(super) use ordering::Ordering;
pub(super) use prepared::Prepared;
pub use program::ProgramSummaries;
use program::{Calls, Kept, next_version, valid_bodies};
pub(super) use reads::address_query;
pub(super) use releases::THROUGH_POINTER;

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
    /// The allocator parameter, or the caller's context allocator when the argument is the zero `Allocator`.
    AllocatorDefault(usize),
    Temporary,
    Watermark,
    Until(ProcId),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Path {
    pub root: Root,
    pub steps: Vec<Step>,
}

impl From<Root> for Path {
    fn from(root: Root) -> Self {
        Self {
            root,
            steps: Vec::new(),
        }
    }
}

impl Path {
    /// The storage an array or a string at `root` points at.
    fn storage(root: Root) -> Self {
        Self {
            root,
            steps: vec![Step::Storage],
        }
    }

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
    Mutation(Mutation),
}

/// A place in a procedure's code that an effect's chain names (the call, free or write that
/// has the effect), kept as an offset from the start of the procedure's header. An edit in
/// another procedure moves this one, not the place within it, so the summary of a procedure
/// that only moved still holds (see `ProgramSummaries::moved`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Site {
    /// Where a long chain was cut.
    Cut,
    /// `start..end`, in bytes from the start of `proc`'s header, in the header's file.
    In {
        proc: ProcId,
        start: i64,
        end: i64,
    },
    /// A span in another file than the header of `proc`: code a macro or an `#insert` put
    /// there.
    At {
        proc: ProcId,
        span: Span,
    },
}

impl Site {
    /// `span`, in the code of `proc`.
    pub(super) fn new(compiler: &Compiler, proc: ProcId, span: Span) -> Self {
        if span == Span::NONE {
            return Self::Cut;
        }

        let header = compiler.proc(proc).lit.header.span;

        if span.file != header.file {
            return Self::At {
                proc,
                span,
            };
        }

        Self::In {
            proc,
            start: i64::from(span.start) - i64::from(header.start),
            end: i64::from(span.end) - i64::from(header.start),
        }
    }

    /// Where the site is in the compile now.
    pub(super) fn span(self, compiler: &Compiler) -> Span {
        match self {
            Self::Cut => Span::NONE,
            Self::In {
                proc,
                start,
                end,
            } => {
                let header = compiler.proc(proc).lit.header.span;
                let at = |offset: i64| u32::try_from(i64::from(header.start) + offset).unwrap_or(0);

                Span {
                    file: header.file,
                    start: at(start),
                    end: at(end),
                }
            }
            Self::At {
                span, ..
            } => span,
        }
    }

    /// Orders the sites of one procedure as their places in the text do.
    pub(super) fn order(self) -> (u8, u32, u32, i64, i64) {
        match self {
            Self::Cut => (0, 0, 0, 0, 0),
            Self::In {
                proc,
                start,
                end,
            } => (1, proc.0, 0, start, end),
            Self::At {
                span, ..
            } => (2, 0, span.file.0, span.start.into(), span.end.into()),
        }
    }

    /// `chain`'s sites where they are in the compile now, each with whether it is a call of
    /// its procedure: one the effect was inferred through.
    pub(super) fn spans(compiler: &Compiler, chain: &[Self]) -> Vec<(Span, bool)> {
        chain
            .iter()
            .map(|site| {
                let span = site.span(compiler);
                let proc = match *site {
                    Self::Cut => None,
                    Self::In {
                        proc, ..
                    }
                    | Self::At {
                        proc, ..
                    } => Some(proc),
                };
                let call = proc
                    .and_then(|proc| program::valid_body(compiler, proc))
                    .is_some_and(|body| {
                        body.blocks.iter().flat_map(|b| &b.events).any(|e| {
                            matches!(e, Event::Call { span: s, .. } | Event::IndirectCall { span: s, .. } if *s == span)
                        })
                    });

                (span, call)
            })
            .collect()
    }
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
    /// What every normal return has read: something at each path or further in, so the paths
    /// before one are there too.
    pub reads: reads::Reads,
    /// What the body may read. The empty path reads the whole pointee.
    pub may_reads: reads::Reads,
    /// The parameters whose address is only compared (see `reads::address_query`).
    pub address_queries: HashSet<usize>,
    pub unknown_write: HashSet<usize>,
    pub escapes: HashSet<usize>,
    /// `(kept, holder)`: the body keeps parameter `kept` where the caller still reaches it,
    /// through parameter `holder` or, for `None`, in a global (see `keeps`).
    pub keeps: HashSet<(usize, Option<usize>)>,
    /// `(result, holder)`: result `result` is an allocation the body also keeps that way.
    pub kept_returns: HashSet<(usize, Option<usize>)>,
    pub normal_return: Option<bool>,
    pub may: HashMap<Effect, Vec<Site>>,
    pub guaranteed: HashMap<Effect, Vec<Site>>,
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
    /// Adds an effect that every normal return has had, by the declaration at `site`.
    fn promise(&mut self, effect: Effect, site: Site) {
        self.may.insert(effect.clone(), vec![site]);
        self.guaranteed.insert(effect, vec![site]);
    }

    /// The files whose code a chain names by its span: `Site::At`, which a move of the file
    /// leaves behind.
    fn files_named(&self) -> impl Iterator<Item = jaic::source::FileId> {
        self.may
            .values()
            .chain(self.guaranteed.values())
            .flatten()
            .filter_map(|site| match site {
                Site::At {
                    span, ..
                } => Some(span.file),
                _ => None,
            })
    }
}

/// Each procedure's summary, shared with the update that keeps it.
pub(in crate::rules) type Procs = HashMap<ProcId, Arc<Summary>>;

#[derive(Default)]
pub(super) struct Summaries {
    pub compile_time: execution::CompileTime,
    pub allocators: allocators::Allocators,
    pub targets: Arc<super::lifetime_targets::Universe>,
    pub procs: Procs,
    /// The memory effects calls declare (see `contracts::seed`).
    memory: contracts::Memory,
    pub sccs: usize,
    pub iterations: usize,
    /// What `Summaries::update` needs, for a build of the whole program.
    kept: Option<Box<Kept>>,
    /// Unique to this build or update, and greater than those before it.
    pub version: u64,
    /// The `version` of the last full build, which every summary changed in.
    rebuilt: u64,
    /// The `version` of the last update each procedure's summary changed in, besides its
    /// spans, when that came after `rebuilt`.
    changed_at: HashMap<ProcId, u64>,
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
    /// The shallowest traversal depth each query found no temporary at: asked again at that
    /// depth or deeper, where fewer routes are left, it finds none either.
    may_field_negatives: std::cell::RefCell<HashMap<FieldQuery, usize>>,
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
    /// `span`, in the body being solved.
    fn site(&self, span: Span) -> Site {
        Site::new(self.compiler, self.body.procedure, span)
    }

    pub(super) fn value(&self, v: Val, summaries: &Procs) -> Option<Path> {
        if self
            .return_guard(v, summaries, &mut Seen::default())?
            .is_some()
        {
            return None;
        }

        self.trace(v, summaries, &mut Seen::default(), 0)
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
        summaries: &Procs,
        visiting: &mut Seen,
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
                path = Path::storage(Root::Local(root_id));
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

            path = Path::from(Root::Parameter(*formal));
        } else {
            path = Path::from(Root::Local(root_id));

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
                        | Root::AllocatorDefault(_)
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
        all: &Procs,
        visiting: &mut Seen,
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

        if let Some(p) = self.stored_address(v, &mut Seen::default()) {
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

    pub(super) fn effects(
        &self,
        callee: ProcId,
        args: &[LifetimeArgument],
        all: &Procs,
        guaranteed: bool,
    ) -> Vec<(Effect, Vec<Site>)> {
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
        all: &Procs,
        guaranteed: bool,
    ) -> Vec<(Effect, Vec<Site>)> {
        let map = if guaranteed {
            &summary.guaranteed
        } else {
            &summary.may
        };
        // Where each argument leads is the same for every effect of the callee.
        let mut traces = HashMap::<usize, Option<Path>>::default();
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

                let mut target = match effect.target.root {
                    Root::Parameter(formal) => {
                        let arg = args.iter().find(|a| a.formal == formal)?;
                        let steps = self.argument_steps(&effect.target, arg)?;
                        let base = traces.entry(formal).or_insert_with(|| {
                            self.argument_trace(arg, all, &mut Seen::default(), 1)
                        });

                        base.clone()?.append(&steps)?
                    }
                    _ => self.substitute(&effect.target, args, all, &mut Seen::default(), 0)?,
                };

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

    fn allocator(&self, args: &[LifetimeArgument], all: &Procs) -> Vec<Effect> {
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
        let (owner, p) = self.materialize_region(path, false)?;

        owner.or(Some(p))
    }

    /// The place `path` names, not the resource that owns it: where a value written through
    /// `path` is, which a release of the owner does not release.
    pub(super) fn materialize_place(&mut self, path: &Path) -> Option<usize> {
        self.materialize_region(path, true).map(|(_, p)| p)
    }

    pub(super) fn materialize_storage(&mut self, path: &Path) -> Option<usize> {
        let (owner, p) = self.materialize_region(path, true)?;

        owner.or(Some(p))
    }

    fn materialize_region(
        &mut self,
        path: &Path,
        contents: bool,
    ) -> Option<(Option<usize>, usize)> {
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

        Some((owner, p))
    }
}

impl Effect {
    /// The effect with no condition.
    fn new(target: impl Into<Path>, kind: Kind) -> Self {
        Self {
            target: target.into(),
            kind,
            guard: None,
        }
    }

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
        let (needed, globals) = match selected::retain(compiler, &mut valid, files) {
            Some((needed, globals)) => (Some(needed), Some(globals)),
            None => (None, None),
        };
        let mut all = contracts::seed(compiler, &valid, needed.as_ref());

        all.allocators = allocators;
        all.version = next_version();
        all.rebuilt = all.version;
        all.program_wide(compiler, &valid, entry_module, None, globals);

        if jaic::interrupt::should_stop() {
            return Self::default();
        }

        // Records made after this are compared at the next `unchanged`.
        let made = jaic::ide::lifetimes::records_made();
        let calls = Calls::build(&valid, &all.targets);

        all.solve(compiler, &valid, &calls, None);

        // A build for a few files is not updated after an edit (`update`).
        if files.is_empty() && !jaic::interrupt::fired() {
            all.kept = Some(Kept::new(&valid, calls, made).into());
        }

        all
    }
}
