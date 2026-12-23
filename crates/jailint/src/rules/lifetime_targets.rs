//! Finite selected procedure values, with explicit open-world sources. Return sets preserve
//! formal procedure parameters so an identity wrapper does not erase a closed caller set.
use std::collections::VecDeque;

use jaic::fxhash::{HashMap, HashSet};
use jaic::ide::lifetimes::{LifetimeBody, LifetimeEvent as Event, LifetimeOperand};
use jaic::ir::Val;
use jaic::sema::{Compiler, ProcId};
use jaic::types::{TypeId, TypeKind};

use super::lifetime_places::Places;

pub(in crate::rules) mod globals;
mod proc_set;
mod scoped;
pub(in crate::rules) use proc_set::ProcSet;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Set {
    pub procedures: ProcSet,
    pub unknown: bool,
    pub(super) formals: HashSet<usize>,
}

impl Set {
    fn join(&mut self, other: &Self) -> bool {
        let before = (self.procedures.len(), self.formals.len(), self.unknown);

        self.procedures.extend(&other.procedures);
        self.formals.extend(&other.formals);
        self.unknown |= other.unknown;
        before != (self.procedures.len(), self.formals.len(), self.unknown)
    }

    pub(super) fn open(mut self) -> Self {
        self.unknown |= !self.formals.is_empty() || self.procedures.is_empty();
        self.formals.clear();
        self
    }

    pub(super) fn ordered(&self) -> Vec<ProcId> {
        self.procedures.ordered()
    }
}

thread_local! {
    static BUILT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// See [`crate::call_targets_built`].
pub(crate) fn built() -> u64 {
    BUILT.get()
}

pub(super) fn count_build() {
    BUILT.set(BUILT.get() + 1);
}

/// `check`, a debug build's comparison with a fresh build, whose builds are not counted.
#[cfg(debug_assertions)]
pub(super) fn uncounted<T>(check: impl FnOnce() -> T) -> T {
    let before = BUILT.get();
    let result = check();

    BUILT.set(before);
    result
}

#[derive(Default, Clone)]
pub(super) struct Universe {
    pub(super) scoped_pointers: HashSet<jaic::ir::GlobalId>,
    bodies: HashMap<ProcId, Local>,
    globals: HashMap<jaic::ir::GlobalId, Set>,
    /// What the globals hold before any body runs (`globals::Globals::initial`).
    initial: HashMap<jaic::ir::GlobalId, Set>,
    /// The bodies the targets were found from (see `reads`): the others add nothing.
    readers: HashSet<ProcId>,
    /// The bodies other bodies' targets can depend on (see `Graph::exports`).
    exporters: HashSet<ProcId>,
}

#[derive(Default, Clone, PartialEq)]
struct Local {
    values: HashMap<Val, Set>,
    returns: HashMap<usize, Set>,
    globals: HashMap<jaic::ir::GlobalId, Set>,
}

impl Universe {
    /// The procedures whose targets differ between `self` and `other`, or `None` when targets
    /// every procedure may read differ (globals, scoped pointers).
    pub(super) fn differences(&self, other: &Self) -> Option<Vec<ProcId>> {
        if self.globals != other.globals || self.scoped_pointers != other.scoped_pointers {
            return None;
        }

        let ids = self.bodies.keys().chain(other.bodies.keys());

        Some(
            ids.filter(|id| self.bodies.get(id) != other.bodies.get(id))
                .copied()
                .collect(),
        )
    }

    /// Whether the targets of `valid` are still those of `self`, found for the same procedures
    /// and globals before `edited` changed: none of those bodies was read, nor is.
    pub(super) fn still(
        &self,
        compiler: &Compiler,
        valid: &HashMap<ProcId, &LifetimeBody>,
        edited: &HashSet<ProcId>,
    ) -> bool {
        edited
            .iter()
            .all(|id| !self.readers.contains(id) && !reads(compiler, valid[id]))
    }

    /// `self`, found for the same procedures and compile before the bodies `edited` changed,
    /// for the bodies as they are now, without solving the others again. `None` when that
    /// cannot be told apart from a build: a body of `edited` could reach another's targets,
    /// before the edit or now, or what the globals start with changed.
    ///
    /// The targets are the least solution of each body's constraints, which read only its
    /// callees' returns and the globals. A body that returns no procedure and names no global
    /// slot gives neither, so the others' solution does not involve it, and its own follows
    /// from theirs.
    pub(super) fn updated(
        &self,
        compiler: &Compiler,
        valid: &HashMap<ProcId, &LifetimeBody>,
        edited: &HashSet<ProcId>,
        entry_module: Option<jaic::sema::ModuleId>,
    ) -> Option<Self> {
        if edited.iter().any(|id| self.exporters.contains(id)) {
            return None;
        }

        let graphs: Vec<_> = edited
            .iter()
            .map(|&id| (id, Graph::new(compiler, valid[&id])))
            .collect();

        if graphs
            .iter()
            .any(|(_, graph)| graph.as_ref().is_some_and(Graph::exports))
            || globals::Globals::build(compiler, valid).initial != self.initial
            || scoped::build(compiler, valid, entry_module) != self.scoped_pointers
        {
            return None;
        }

        let mut this = self.clone();

        for &(id, ref graph) in &graphs {
            this.bodies.remove(&id);
            this.readers.remove(&id);

            if reads(compiler, valid[&id]) {
                this.readers.insert(id);
            }

            if let Some(graph) = graph {
                // Its own callees' returns, itself among them, are all it reads that can
                // still grow, and it returns nothing.
                let solved = graph.solve(&this, valid);

                this.bodies.insert(id, solved);
            }
        }

        Some(this)
    }

    /// Whether `self` and `other` hold the same targets, found the same way.
    #[cfg(debug_assertions)]
    pub(super) fn same(&self, other: &Self) -> bool {
        self.scoped_pointers == other.scoped_pointers
            && self.bodies == other.bodies
            && self.globals == other.globals
            && self.initial == other.initial
            && self.readers == other.readers
            && self.exporters == other.exporters
    }

    pub(super) fn build(
        compiler: &Compiler,
        valid: &HashMap<ProcId, &LifetimeBody>,
        entry_module: Option<jaic::sema::ModuleId>,
        known: Option<globals::Globals>,
    ) -> Self {
        let globals = match known {
            Some(known) => {
                debug_assert_eq!(known, globals::Globals::build(compiler, valid));
                known
            }
            None => globals::Globals::build(compiler, valid),
        };
        let graphs: HashMap<_, _> = valid
            .iter()
            .filter_map(|(&id, body)| Graph::new(compiler, body).map(|g| (id, g)))
            .collect();
        let mut this = Self {
            globals: globals.initial.clone(),
            initial: globals.initial,
            scoped_pointers: scoped::build(compiler, valid, entry_module),
            readers: valid
                .iter()
                .filter(|(_, body)| reads(compiler, body))
                .map(|(&id, _)| id)
                .collect(),
            exporters: graphs
                .iter()
                .filter(|(_, graph)| graph.exports())
                .map(|(&id, _)| id)
                .collect(),
            ..Self::default()
        };
        let mut ids: Vec<_> = graphs.keys().copied().collect();

        ids.sort_unstable_by_key(|id| id.0);

        loop {
            let mut changed = false;

            for &id in &ids {
                // A stopped pass is thrown away.
                if jaic::interrupt::should_stop() {
                    return this;
                }

                let next = graphs[&id].solve(&this, valid);

                for (global, mut set) in next.globals {
                    set.unknown |= !set.formals.is_empty();
                    set.formals.clear();
                    changed |= this.globals.entry(global).or_default().join(&set);
                }

                let old = this.bodies.entry(id).or_default();

                for (v, set) in next.values {
                    changed |= old.values.entry(v).or_default().join(&set);
                }

                for (v, set) in next.returns {
                    changed |= old.returns.entry(v).or_default().join(&set);
                }
            }

            if !changed {
                break;
            }
        }

        this
    }

    pub(super) fn get(&self, body: ProcId, value: Val) -> Set {
        self.bodies
            .get(&body)
            .and_then(|b| b.values.get(&value))
            .cloned()
            .unwrap_or_default()
            .open()
    }
}

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
enum Cell {
    Value(Val),
    Place(usize),
}

struct Call {
    destination: usize,
    callee: Callee,
    arguments: HashMap<usize, usize>,
    result: usize,
}

enum Callee {
    Direct(ProcId),
    Indirect(usize),
}

#[derive(Default)]
struct Graph {
    ids: HashMap<Cell, usize>,
    seeds: Vec<Set>,
    defined: Vec<bool>,
    forward: Vec<Vec<usize>>,
    calls: Vec<Call>,
    returns: Vec<(usize, usize)>,
    globals: Vec<(jaic::ir::GlobalId, usize)>,
}

fn procedure(compiler: &Compiler, ty: TypeId) -> bool {
    matches!(compiler.ty.types.kind(ty), TypeKind::Proc(_))
}

/// Whether `event` makes, moves or calls a procedure value: a body with none has no `Graph`.
fn holds_procedure(compiler: &Compiler, event: &Event) -> bool {
    match event {
        Event::Procedure {
            ..
        }
        | Event::IndirectCall {
            allocator: false, ..
        } => true,
        Event::Parameter {
            ty, ..
        }
        | Event::Load {
            ty, ..
        }
        | Event::Store {
            ty, ..
        }
        | Event::Return {
            ty, ..
        } => procedure(compiler, *ty),
        Event::Call {
            results, ..
        } => results.iter().any(|(_, _, ty)| procedure(compiler, *ty)),
        _ => false,
    }
}

/// Whether `build` reads anything of `body`: procedure values, or a place of a global, which
/// `globals` and `scoped` look at.
fn reads(compiler: &Compiler, body: &LifetimeBody) -> bool {
    body.blocks.iter().flat_map(|b| &b.events).any(|e| {
        holds_procedure(compiler, e)
            || matches!(e, Event::Expression {
                operand: LifetimeOperand::Place(_),
                entity: Some(entity),
                ..
            } if matches!(
                compiler.entity(*entity).state,
                jaic::sema::scope::EntityState::Done(jaic::sema::scope::Resolved::Global {
                    storage: jaic::ir::Storage::Data(_),
                    ..
                })
            ))
    })
}

impl Graph {
    fn id(&mut self, cell: Cell) -> usize {
        if let Some(&id) = self.ids.get(&cell) {
            return id;
        }

        let id = self.seeds.len();

        self.ids.insert(cell, id);
        self.seeds.push(Set::default());
        self.defined.push(false);
        self.forward.push(Vec::new());
        id
    }

    fn edge(&mut self, destination: Cell, source: Cell) {
        let a = self.id(destination);
        let b = self.id(source);

        self.forward[b].push(a);
        self.defined[a] = true;
    }

    fn new(compiler: &Compiler, body: &LifetimeBody) -> Option<Self> {
        let events: Vec<_> = body.blocks.iter().flat_map(|b| &b.events).collect();

        if !events.iter().any(|e| holds_procedure(compiler, e)) {
            return None;
        }

        let mut places = Places::new(compiler, body);
        let owned: HashSet<_> = body.stack_places.iter().copied().collect();
        let exposed: HashSet<_> = events
            .iter()
            .filter_map(|e| match e {
                Event::Address {
                    place,
                    ty,
                    ..
                } => Some(places.place(*place, *ty)),
                _ => None,
            })
            .collect();
        let global_slots = globals::slots(compiler, body);
        let mut global_places = HashMap::default();

        for (&value, slot) in &global_slots {
            let p = places.place(value, slot.ty);

            global_places.insert(p, slot.global);
        }

        let mut graph = Self::default();

        for (&place, &global) in &global_places {
            let cell = graph.id(Cell::Place(place));

            graph.defined[cell] = true;
            graph.globals.push((global, cell));
        }

        for e in &events {
            match *e {
                Event::Procedure {
                    value,
                    callee,
                    ..
                } => {
                    let n = graph.id(Cell::Value(*value));

                    graph.seeds[n].procedures.insert(*callee);
                    graph.defined[n] = true;
                }
                Event::Parameter {
                    incoming,
                    formal,
                    ty,
                    ..
                } if procedure(compiler, *ty) => {
                    let n = graph.id(Cell::Value(*incoming));

                    graph.seeds[n].formals.insert(*formal);
                    graph.defined[n] = true;
                }
                Event::Store {
                    place,
                    value,
                    ty,
                    ..
                } if procedure(compiler, *ty) => {
                    if matches!(
                        e,
                        Event::Store {
                            constant: Some(0),
                            ..
                        }
                    ) {
                        let n = graph.id(Cell::Value(*value));

                        graph.defined[n] = true;
                    }

                    graph.edge(Cell::Place(places.place(*place, *ty)), Cell::Value(*value));
                }
                Event::Load {
                    place,
                    value,
                    ty,
                    ..
                } if procedure(compiler, *ty) => {
                    let p = places.place(*place, *ty);

                    graph.edge(Cell::Value(*value), Cell::Place(p));

                    if !global_places.contains_key(&p)
                        && (!owned.contains(&places.paths[p].0.0)
                            || places.unresolved(p)
                            || exposed.contains(&p)
                            || places.ancestors(p).any(|a| exposed.contains(&a)))
                    {
                        let n = graph.id(Cell::Place(p));

                        graph.seeds[n].unknown = true;
                    }
                }
                Event::Call {
                    callee,
                    args,
                    results,
                    expands: false,
                    ..
                } => graph.call(compiler, Callee::Direct(*callee), args, results),
                Event::IndirectCall {
                    callee,
                    args,
                    results,
                    allocator: false,
                    ..
                } => {
                    let n = graph.id(Cell::Value(*callee));

                    graph.call(compiler, Callee::Indirect(n), args, results);
                }
                Event::Return {
                    value,
                    index,
                    ty,
                    ..
                } if procedure(compiler, *ty) => {
                    let n = graph.id(Cell::Value(*value));

                    graph.returns.push((*index, n));
                }
                _ => {}
            }
        }

        // Copy edges may erase a procedure type (e.g. through *void) and recover it later.
        // Follow only the backwards closure of values needed by a typed operation.
        let copies: HashMap<_, Vec<_>> = events
            .iter()
            .filter_map(|e| match e {
                Event::Copy {
                    value,
                    source,
                } => Some((*value, *source)),
                _ => None,
            })
            .fold(HashMap::default(), |mut map, (v, source)| {
                map.entry(v).or_default().push(source);
                map
            });
        let mut queue: VecDeque<_> = graph
            .ids
            .keys()
            .filter_map(|k| match k {
                Cell::Value(v) => Some(*v),
                Cell::Place(_) => None,
            })
            .collect();
        let mut seen = HashSet::default();

        while let Some(v) = queue.pop_front() {
            if !seen.insert(v) {
                continue;
            }

            for &source in copies.get(&v).into_iter().flatten() {
                graph.edge(Cell::Value(v), Cell::Value(source));
                queue.push_back(source);
            }
        }

        for (n, defined) in graph.defined.iter().enumerate() {
            graph.seeds[n].unknown |= !defined;
        }

        Some(graph)
    }

    fn call(
        &mut self,
        compiler: &Compiler,
        callee: Callee,
        args: &[jaic::ide::lifetimes::LifetimeArgument],
        results: &[(usize, Val, TypeId)],
    ) {
        let args: HashMap<_, _> = args
            .iter()
            .filter(|a| procedure(compiler, a.ty))
            .filter_map(|a| match a.operand {
                LifetimeOperand::Value(v) | LifetimeOperand::Place(v) => {
                    let n = self.id(Cell::Value(v));

                    if a.constant == Some(0) {
                        self.defined[n] = true;
                    }

                    Some((a.formal, n))
                }
                LifetimeOperand::Other => None,
            })
            .collect();

        for &(result, value, ty) in results {
            if !procedure(compiler, ty) {
                continue;
            }

            let destination = self.id(Cell::Value(value));

            self.defined[destination] = true;
            self.calls.push(Call {
                destination,
                callee: match callee {
                    Callee::Direct(p) => Callee::Direct(p),
                    Callee::Indirect(n) => Callee::Indirect(n),
                },
                arguments: args.clone(),
                result,
            });
        }
    }

    /// Whether the body can give another one targets: it returns a procedure, or names a
    /// global that holds one.
    fn exports(&self) -> bool {
        !self.returns.is_empty() || !self.globals.is_empty()
    }

    fn solve(&self, all: &Universe, valid: &HashMap<ProcId, &LifetimeBody>) -> Local {
        let mut values = self.seeds.clone();

        for &(global, n) in &self.globals {
            if let Some(set) = all.globals.get(&global) {
                values[n].join(set);
            }
        }

        loop {
            let mut changed = false;

            for (from, tos) in self.forward.iter().enumerate() {
                let set = values[from].clone();

                for &to in tos {
                    changed |= values[to].join(&set);
                }
            }

            for call in &self.calls {
                let targets = match call.callee {
                    Callee::Direct(p) => Set {
                        procedures: ProcSet::from_iter([p]),
                        ..Set::default()
                    },
                    Callee::Indirect(n) => values[n].clone(),
                };
                let mut result = Set {
                    unknown: targets.unknown || !targets.formals.is_empty(),
                    ..Set::default()
                };

                for proc in targets.procedures {
                    if !valid.contains_key(&proc) {
                        result.unknown = true;
                        continue;
                    }

                    let Some(set) = all
                        .bodies
                        .get(&proc)
                        .and_then(|b| b.returns.get(&call.result))
                    else {
                        continue;
                    };

                    result.procedures.extend(&set.procedures);
                    result.unknown |= set.unknown;

                    for formal in &set.formals {
                        if let Some(&n) = call.arguments.get(formal) {
                            result.join(&values[n]);
                        } else {
                            result.unknown = true;
                        }
                    }
                }

                changed |= values[call.destination].join(&result);
            }

            if !changed {
                break;
            }
        }

        let mut result = Local::default();

        for &(global, n) in &self.globals {
            result.globals.entry(global).or_default().join(&values[n]);
        }

        for (cell, n) in &self.ids {
            if let Cell::Value(v) = cell {
                result.values.insert(*v, values[*n].clone());
            }
        }

        for &(index, n) in &self.returns {
            result.returns.entry(index).or_default().join(&values[n]);
        }

        result
    }
}
