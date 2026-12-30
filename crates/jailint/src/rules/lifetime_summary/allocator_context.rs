//! Statement-ordered allocator selections, including saved values and scope restoration.
use jaic::{
    ide::lifetimes::{LifetimeArgument, LifetimeComparison},
    ir::{CmpOp, Val},
    sema::Compiler,
    types::TypeId,
};

use super::allocators::Allocators;
use super::{Event, HashMap, LifetimeBody, LifetimeOperand, Places, Procs, Projection, Root};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::rules) enum Selection {
    Caller,
    Parameter(usize),
    Heap,
    Temporary,
    /// The zero `Allocator`, which stands for the context allocator where a default is documented as such.
    Zero,
    /// `Parameter(n)`, or the context allocator when parameter `n` is the zero `Allocator`.
    Defaulted(usize),
    #[default]
    Unknown,
}

impl Selection {
    pub(crate) fn root(self) -> Option<Root> {
        Some(match self {
            Self::Caller => Root::CallerAllocator,
            Self::Parameter(n) => Root::AllocatorParameter(n),
            Self::Heap => Root::Heap,
            Self::Temporary => Root::Temporary,
            Self::Defaulted(n) => Root::AllocatorDefault(n),
            Self::Zero | Self::Unknown => return None,
        })
    }
}

#[derive(Default)]
pub(super) struct Context {
    pub calls: HashMap<Val, Selection>,
    pub arguments: HashMap<(Val, usize), Selection>,
    pub changes_allocator: bool,
    pub indirect: HashMap<Val, Selection>,
    pub sites: HashMap<(usize, usize), Selection>,
    pub site_arguments: HashMap<((usize, usize), usize), Selection>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct State {
    values: HashMap<Val, Selection>,
    slots: HashMap<usize, Selection>,
    contexts: HashMap<Val, Selection>,
    current: Option<Val>,
    /// Allocator parameters known to be the zero `Allocator` / not zero on the path taken here.
    zero: Vec<usize>,
    nonzero: Vec<usize>,
}

impl State {
    /// What a value holds after two paths meet. Parameter `n` on the path where it is not zero and the
    /// caller's allocator on the path where it is zero is `Defaulted(n)`.
    fn meet(
        (nonzero, zero): (&[usize], &[usize]),
        other: &Self,
        mine: Selection,
        theirs: Selection,
    ) -> Option<Selection> {
        if mine == theirs {
            return Some(mine);
        }

        match (mine, theirs) {
            (Selection::Parameter(n), Selection::Caller)
                if nonzero.contains(&n) && other.zero.contains(&n) =>
            {
                Some(Selection::Defaulted(n))
            }
            (Selection::Caller, Selection::Parameter(n))
                if zero.contains(&n) && other.nonzero.contains(&n) =>
            {
                Some(Selection::Defaulted(n))
            }
            _ => None,
        }
    }

    /// Keeps what both paths agree on; whether that changed anything here.
    fn merge(&mut self, other: &Self) -> bool {
        let Self {
            values,
            slots,
            contexts,
            current,
            zero,
            nonzero,
        } = self;
        let mut changed = false;
        let mut join = |theirs: Option<Selection>, mine: &mut Selection| {
            let Some(theirs) = theirs else {
                changed = true;
                return false;
            };

            let Some(kept) = Self::meet((nonzero, zero), other, *mine, theirs) else {
                changed = true;
                return false;
            };

            changed |= kept != *mine;
            *mine = kept;
            true
        };

        values.retain(|k, v| join(other.values.get(k).copied(), v));
        slots.retain(|k, v| join(other.slots.get(k).copied(), v));

        let kept = (zero.len(), nonzero.len(), contexts.len());

        zero.retain(|n| other.zero.contains(n));
        nonzero.retain(|n| other.nonzero.contains(n));
        contexts.retain(|k, v| other.contexts.get(k) == Some(v));
        changed |= kept != (zero.len(), nonzero.len(), contexts.len());

        if *current != other.current && current.is_some() {
            *current = None;
            changed = true;
        }

        changed
    }
}

impl Context {
    /// Notes that the procedure changes the context's allocator when the context it returns
    /// holds another than the one it was called with.
    fn record_return(
        &mut self,
        c: &Compiler,
        body: &LifetimeBody,
        places: &mut Places,
        state: &State,
        context_ty: TypeId,
    ) {
        let entry = places.place(Val(0), context_ty);
        let entry = context_root(places, entry);
        let has_context = c.pr.procs[body.procedure.0 as usize]
            .sig
            .as_ref()
            .is_some_and(|s| s.has_context);
        let returned = state
            .contexts
            .get(&entry)
            .copied()
            .unwrap_or(Selection::Unknown);

        self.changes_allocator |= has_context && returned != Selection::Caller;
    }

    /// Joins the allocator a call at `site` runs under, and the allocators passed to it.
    fn record_call(
        &mut self,
        state: &State,
        site: (usize, usize),
        allocator_ty: TypeId,
        args: &[LifetimeArgument],
        results: &[(usize, Val, TypeId)],
    ) {
        let role = state
            .current
            .and_then(|p| state.contexts.get(&p).copied())
            .unwrap_or(Selection::Caller);
        let passed = |arg: &LifetimeArgument| {
            operand(arg.operand)
                .and_then(|v| state.values.get(&v).copied())
                .unwrap_or_default()
        };

        join(&mut self.sites, site, role);

        for arg in args.iter().filter(|a| a.ty == allocator_ty) {
            join(&mut self.site_arguments, (site, arg.formal), passed(arg));
        }

        for &(_, v, _) in results {
            join(&mut self.calls, v, role);

            for arg in args.iter().filter(|a| a.ty == allocator_ty) {
                join(&mut self.arguments, (v, arg.formal), passed(arg));
            }
        }
    }

    pub(super) fn build(
        c: &Compiler,
        body: &LifetimeBody,
        places: &mut Places,
        allocators: &Allocators,
        all: &Procs,
    ) -> Self {
        let mut out = Self::default();
        let Some(allocator_ty) = allocators.ty else {
            return out;
        };
        let relevant = touches_allocator(body, allocator_ty, all);

        if !relevant {
            return out;
        }

        // The program's `Context`, then any other the body read: the body may hold one
        // without naming `context` (a parameter, an implicit context).
        let context_types: Vec<_> =
            c.ty.context_type
                .into_iter()
                .chain(body.context_types.iter().copied())
                .collect();
        let context_ty = context_types.first().copied();
        let constants: HashMap<_, _> = body
            .globals
            .iter()
            .filter_map(|(v, g)| {
                allocators
                    .constants
                    .get(g)
                    .copied()
                    .or_else(|| zero_image(c, *g, allocator_ty).then_some(Selection::Zero))
                    .map(|s| (*v, s))
            })
            .collect();
        let comparisons: HashMap<_, _> = body.comparisons.iter().map(|c| (c.value, c)).collect();
        let mut states = vec![None; body.blocks.len()];

        if states.is_empty() {
            return out;
        }

        states[0] = Some(State {
            values: constants,
            ..State::default()
        });
        let mut queue = std::collections::VecDeque::from([0]);
        let mut queued = vec![false; body.blocks.len()];

        queued[0] = true;

        while let Some(block) = queue.pop_front() {
            queued[block] = false;
            let mut state = states[block].clone().unwrap();
            // The allocator parameter this block branches on: (parameter, zero edge, nonzero edge).
            let mut null_test = None;

            for (ordinal, event) in body.blocks[block].events.iter().enumerate() {
                match event {
                    Event::Parameter {
                        formal,
                        incoming,
                        place,
                        ty,
                        ..
                    } if *ty == allocator_ty => {
                        let role = Selection::Parameter(*formal);

                        state.values.insert(*incoming, role);
                        state.values.insert(*place, role);
                        state.slots.insert(places.place(*place, *ty), role);
                    }
                    Event::ContextSet {
                        value,
                    } => {
                        if let Some(ty) = context_ty {
                            let id = places.place(*value, ty);
                            let id = context_root(places, id);

                            if *value == Val(0) {
                                state.contexts.entry(id).or_insert(Selection::Caller);
                            }

                            state.current = Some(id);
                        }
                    }
                    Event::Field {
                        result,
                        result_ty,
                        name,
                        base_ty,
                        base,
                        ..
                    } if *result_ty == allocator_ty && context_types.contains(base_ty) => {
                        if let (Some(result), Some(base)) = (operand(*result), operand(*base)) {
                            let id = places.place(base, *base_ty);
                            let root = context_root(places, id);
                            let role = if name.as_str() == "allocator" {
                                state.contexts.get(&root).copied().unwrap_or_default()
                            } else {
                                Selection::Unknown
                            };

                            state.values.insert(result, role);
                        }
                    }
                    Event::Load {
                        place,
                        value,
                        ty,
                        ..
                    } if *ty == allocator_ty => {
                        let id = places.place(*place, *ty);
                        let ((..), path) = &places.paths[id];
                        let root = context_root(places, id);
                        let role = match path.as_slice() {
                            [Projection::Field(n)] if n.as_str() == "allocator" => {
                                state.contexts.get(&root).copied().unwrap_or_default()
                            }
                            _ => state
                                .slots
                                .get(&id)
                                .copied()
                                .or_else(|| state.values.get(place).copied())
                                .unwrap_or_default(),
                        };

                        state.values.insert(*value, role);
                    }
                    Event::Load {
                        place,
                        value,
                        ty,
                        ..
                    } => {
                        let id = places.place(*place, *ty);
                        let root = places.root_of(id);

                        if matches!(places.paths[id].1.as_slice(), [Projection::Field(n)] if n.as_str() == "proc")
                            && places.paths[root].0.1 == allocator_ty
                        {
                            let role = state
                                .slots
                                .get(&root)
                                .copied()
                                .or_else(|| state.values.get(&places.paths[root].0.0).copied())
                                .unwrap_or_default();

                            state.values.insert(*value, role);
                        }
                    }
                    Event::Store {
                        place,
                        value,
                        ty,
                        ..
                    } if *ty == allocator_ty => {
                        let id = places.place(*place, *ty);
                        let role = state.values.get(value).copied().unwrap_or_default();

                        state.slots.insert(id, role);
                        state.values.insert(*place, role);

                        if matches!(places.paths[id].1.as_slice(), [Projection::Field(n)] if n.as_str() == "allocator")
                        {
                            state.contexts.insert(context_root(places, id), role);
                        }
                    }
                    Event::Store {
                        place,
                        value,
                        ty,
                        ..
                    } if context_types.contains(ty) => {
                        let source = places.place(*value, *ty);
                        let target = places.place(*place, *ty);
                        let role = state
                            .contexts
                            .get(&context_root(places, source))
                            .copied()
                            .unwrap_or_default();

                        state.contexts.insert(context_root(places, target), role);
                    }
                    Event::Initialize {
                        place,
                        ty,
                        ..
                    } if *ty == allocator_ty => {
                        let id = places.place(*place, *ty);

                        state.slots.insert(id, Selection::Zero);
                        state.values.insert(*place, Selection::Zero);
                    }
                    Event::Branch {
                        condition,
                        then_block,
                        else_block,
                        ..
                    } if then_block != else_block => {
                        if let Some(cmp) = comparisons.get(condition) {
                            null_test = null_test_of(&state, cmp, *then_block, *else_block);
                        }
                    }
                    Event::Copy {
                        value,
                        source,
                    } => {
                        if let Some(role) = state.values.get(source).copied() {
                            state.values.insert(*value, role);
                        }
                    }
                    Event::Call {
                        args,
                        results,
                        expands: false,
                        callee,
                        ..
                    } => {
                        out.record_call(&state, (block, ordinal), allocator_ty, args, results);

                        if all.get(callee).is_some_and(|s| s.changes_allocator)
                            && let Some(p) = state.current
                        {
                            state.contexts.insert(p, Selection::Unknown);
                        }
                    }
                    Event::IndirectCall {
                        callee,
                        allocator: true,
                        ..
                    } => {
                        let role = state.values.get(callee).copied().unwrap_or_default();

                        join(&mut out.indirect, *callee, role);
                    }
                    Event::Return {
                        ..
                    } => {
                        if let Some(ty) = context_ty {
                            out.record_return(c, body, places, &state, ty);
                        }
                    }
                    _ => {}
                }
            }

            for &next in &body.blocks[block].successors {
                let mut state = state.clone();

                if let Some((n, zero, nonzero)) = null_test {
                    if next == zero {
                        state.zero.push(n);
                    } else if next == nonzero {
                        state.nonzero.push(n);
                    }
                }

                let changed = if let Some(old) = &mut states[next] {
                    old.merge(&state)
                } else {
                    states[next] = Some(state);
                    true
                };

                if changed && !queued[next] {
                    queue.push_back(next);
                    queued[next] = true;
                }
            }
        }

        out
    }
}

/// Whether the body reads, writes or passes an `Allocator`, or calls a procedure that changes the
/// context's.
fn touches_allocator(body: &LifetimeBody, allocator_ty: TypeId, all: &Procs) -> bool {
    body.blocks.iter().flat_map(|b| &b.events).any(|e| match e {
        Event::Field {
            result_ty: ty, ..
        }
        | Event::Load {
            ty, ..
        }
        | Event::Store {
            ty, ..
        }
        | Event::Parameter {
            ty, ..
        } => *ty == allocator_ty,
        Event::Call {
            callee, ..
        } => all.get(callee).is_some_and(|s| s.changes_allocator),
        _ => false,
    })
}

/// The allocator parameter a branch on `cmp` tests against null: (parameter, the block taken when
/// it is zero, the block taken when it is not).
fn null_test_of(
    state: &State,
    cmp: &LifetimeComparison,
    then_block: usize,
    else_block: usize,
) -> Option<(usize, usize, usize)> {
    if cmp.ty != jaic::ir::Ty::Ptr {
        return None;
    }

    let tested = if cmp.right_constant == Some(0) {
        cmp.left
    } else if cmp.left_constant == Some(0) {
        cmp.right
    } else {
        return None;
    };
    let (zero, nonzero) = match cmp.op {
        CmpOp::Eq => (then_block, else_block),
        CmpOp::Ne => (else_block, then_block),
        _ => return None,
    };

    match state.values.get(&tested) {
        Some(Selection::Parameter(n)) => Some((*n, zero, nonzero)),
        _ => None,
    }
}

/// A constant `Allocator` whose bytes are all zero, such as the default `Allocator.{}`.
fn zero_image(c: &Compiler, id: jaic::ir::GlobalId, allocator_ty: TypeId) -> bool {
    let global = &c.out.program.globals[id.0 as usize];

    global.read_only
        && global.relocs.is_empty()
        && global.size == c.ty.types.size_of(allocator_ty)
        && global.init.iter().all(|&b| b == 0)
}

fn context_root(places: &Places, place: usize) -> Val {
    places.paths[places.root_of(place)].0.0
}

fn operand(op: LifetimeOperand) -> Option<Val> {
    match op {
        LifetimeOperand::Value(v) | LifetimeOperand::Place(v) => Some(v),
        LifetimeOperand::Other => None,
    }
}

fn join<K: Eq + std::hash::Hash>(map: &mut HashMap<K, Selection>, key: K, role: Selection) {
    map.entry(key)
        .and_modify(|old| {
            if *old != role {
                *old = Selection::Unknown;
            }
        })
        .or_insert(role);
}

impl super::Resolver<'_> {
    /// Forgets the origins found so far.
    pub(super) fn forget(&self) {
        self.field_origins.borrow_mut().clear();
        self.may_field_origins.borrow_mut().clear();
        self.may_field_negatives.borrow_mut().clear();
    }

    /// Reads the summaries of `all` again.
    pub(super) fn refresh_context(&mut self, all: &Procs) {
        self.forget();
        self.context = Context::build(
            self.compiler,
            self.body,
            &mut self.places,
            self.allocators,
            all,
        );
    }

    pub(super) fn allocation_root(
        &self,
        root: &Root,
        result: Val,
        args: &[super::LifetimeArgument],
    ) -> Option<Root> {
        match root {
            Root::CallerAllocator => self
                .context
                .calls
                .get(&result)
                .copied()
                .unwrap_or(Selection::Caller)
                .root(),
            Root::AllocatorParameter(n) => self
                .context
                .arguments
                .get(&(result, *n))
                .copied()
                .unwrap_or_else(|| {
                    args.iter()
                        .find(|a| a.formal == *n)
                        .and_then(|a| operand(a.operand))
                        .and_then(|v| self.context.indirect.get(&v).copied())
                        .unwrap_or_default()
                })
                .root(),
            Root::AllocatorDefault(n) => {
                let argument = self
                    .context
                    .arguments
                    .get(&(result, *n))
                    .copied()
                    .unwrap_or_default();

                self.default_root(argument, || {
                    self.context
                        .calls
                        .get(&result)
                        .copied()
                        .unwrap_or(Selection::Caller)
                })
            }
            _ => Some(root.clone()),
        }
    }

    /// The allocator a `Root::AllocatorDefault` stands for given the argument passed: the zero `Allocator` means the
    /// context allocator of the call, an allocator parameter of this body may be zero, and anything else is itself.
    pub(super) fn default_root(
        &self,
        argument: Selection,
        context: impl FnOnce() -> Selection,
    ) -> Option<Root> {
        match argument {
            Selection::Zero => context().root(),
            Selection::Parameter(n) => Some(Root::AllocatorDefault(n)),
            other => other.root(),
        }
    }
}
