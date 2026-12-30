//! Lifetime CFG built from the optional checker's per-instantiation semantic sidecar.
//! Joins union states; only a sole DEAD state is a must proof. Copies transfer provenance
//! at their actual control-flow position, never through a mutable checker-wide alias table.
use std::collections::{BTreeMap, VecDeque};
use std::ops::ControlFlow;
use std::rc::Rc;

use jaic::fxhash::{HashMap, HashSet};
use jaic::ide::IdeFacts;
use jaic::ide::lifetimes::{LifetimeBody, LifetimeEvent as Event, LifetimeOperand};
use jaic::ir::Val;
use jaic::sema::{ScopeId, procs::BodyState};
use jaic::source::Span;
use jaic::types::{ArrayKind, TypeId, TypeKind};

use super::{
    finding,
    lifetime_places::{Places, Projection},
    lifetime_summary::{Kind, Prepared, Resolver, Summaries},
};
use crate::{Finding, syntax::Cx};

mod build;
mod capacity;
mod controls;
mod effects;
mod index;
mod moved;
mod paths;
mod region;
pub(super) mod resources;
mod sweep;

use effects::{End, Question, Release, What};
use resources::Origin;
use sweep::{Candidate, DEAD, LIVE, Outcome, Sweep};

fn dead(cx: &Cx, state: u8) -> bool {
    if cx.lifetime_mode == jacket_config::LifetimeMode::Strict {
        state & DEAD != 0
    } else {
        state == DEAD
    }
}

use build::{Built, Procedure};
mod iteration;
mod table;
mod tasks;
mod witness;

use super::lifetime_movement::{
    Action, Mutation, Selector,
    facts::{Facts, Site},
};


/// Every block holds one, so what is large and rare is boxed.
#[derive(Clone)]
enum Op {
    Nop,
    Control(usize),
    Decision(Span, usize, usize, Option<tasks::Token>, Val),
    Indirect(Box<super::lifetime_targets::Set>, Span),
    Use(usize, Span),
    ObserveValue(usize, Span),
    Borrow(Box<Borrow>),
    ForgetElement(usize),
    /// The place of a subscript that is evaluated again: it may name another element now.
    Select(usize),
    Iteration {
        region: usize,
        index: usize,
        reverse: bool,
        name: jaic::intern::Sym,
        index_name: jaic::intern::Sym,
        span: Span,
        advance: bool,
    },
    IterationMutation(usize, Box<Mutation>, Span),
    IndexWrite(usize),
    PointerLoad(usize, usize, usize, Span),
    Copy(Vec<(usize, usize)>),
    Define(usize),
    Replace(usize),
    EmptyArray(usize),
    Capacity(usize, capacity::Change, Span),
    End(End),
    Barrier,
    Stop,
    Task(tasks::Op),
    /// A load of a dynamic array's data: released when the array's storage was (the second, the
    /// array's data place, which the release kills).
    Inherit((usize, usize)),
    Read {
        cell: usize,
        span: Span,
        /// For a read made by a callee, the member chains it may read through the value; `None`
        /// means the whole pointee (a read in this body, or a callee that can't be narrowed).
        members: Option<Vec<Vec<jaic::intern::Sym>>>,
    },
    /// The cell takes a pointer to storage of this origin.
    Seed {
        possible: bool,
        cell: usize,
        origin: Origin,
        span: Span,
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
    /// The cell takes the watermark of temporary storage.
    Mark(usize),
    Exit,
}

#[derive(Clone)]
struct Block {
    op: Op,
    next: Vec<usize>,
    site: Option<Span>,
}

/// A pointer taken into storage: `cell` points into the storage of the place `region`.
#[derive(Clone, Copy)]
struct Borrow {
    cell: usize,
    region: usize,
    part: Part,
    span: Span,
}

/// What of a place a pointer borrows.
#[derive(Clone, Copy)]
enum Part {
    /// Its storage.
    Whole,
    /// One element, of an array this long when that is known.
    Element(Selector, Option<i128>),
    /// An entry of a container that says so (`@BorrowsElement`), wherever it is stored.
    Entry(Selector),
}

/// One procedure's CFG as one question sees it.
struct Model<'a> {
    built: &'a Built,
    places: Places,
    /// The places whose address went where the analysis cannot follow it.
    exposures: HashSet<usize>,
}

impl Model<'_> {
    /// Whether the address of `place`, or of a place holding it, was taken.
    fn exposed(&self, place: usize) -> bool {
        std::iter::once(place)
            .chain(self.places.ancestors(place))
            .any(|p| self.exposures.contains(&p))
    }

    /// Why the storage of `region` cannot be followed.
    fn rejects(&self, region: usize) -> Option<&'static str> {
        if self.places.unresolved(region) && !self.places.stable_projection(region) {
            Some("indirect-region")
        } else if self.exposed(region) {
            Some("address-exposed")
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Cell {
    Place(usize),
    Value(Val),
}

#[derive(Clone, Default)]
struct Cells {
    ids: HashMap<Cell, usize>,
    values: Vec<Cell>,
}

impl Cells {
    fn id(&mut self, key: Cell) -> usize {
        let n = self.ids.len();

        *self.ids.entry(key).or_insert_with(|| {
            self.values.push(key);
            n
        })
    }
}

fn resizable(cx: &Cx, places: &Places, p: usize) -> bool {
    places.types.get(&p).is_some_and(|&ty| {
        matches!(
            cx.compiler.ty.types.kind(ty),
            TypeKind::Array {
                kind: ArrayKind::Resizable,
                ..
            }
        )
    })
}

fn inside(cx: &Cx, child: ScopeId, parent: ScopeId) -> bool {
    std::iter::successors(Some(child), |s| {
        cx.compiler.ns.scopes.get(s.0 as usize)?.parent
    })
    .any(|scope| scope == parent)
}

fn contains(outer: Span, inner: Span) -> bool {
    outer.file == inner.file && outer.start <= inner.start && outer.end >= inner.end
}

fn view(cx: &Cx, ty: TypeId) -> bool {
    matches!(
        cx.compiler.ty.types.kind(ty),
        TypeKind::String
            | TypeKind::Array {
                kind: ArrayKind::View,
                ..
            }
    )
}


/// What the rules that read lifetime CFGs found in one file.
#[derive(Default)]
pub(crate) struct Findings {
    pub(crate) resources: resources::Reports,
    pub(crate) pointer_lifetime: Vec<Finding>,
    pub(crate) pointer_into_resizable: Vec<Finding>,
    pub(crate) remove_in_for: Vec<Finding>,
}

static ALLOCATIONS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The allocations the lifetime passes have requested, building the program's summaries aside, counted when
/// `jaic::memory_limit::count_allocations` is on and nothing else allocates (a run of one job).
pub(crate) fn allocations() -> u64 {
    ALLOCATIONS.load(std::sync::atomic::Ordering::Relaxed)
}

/// The findings in `cx`'s file of the rules that read lifetime CFGs and are on there, worked
/// out once per file. Each procedure's CFG is built once, read by each of those rules in turn
/// and dropped, so the pass holds one procedure's CFG at a time.
pub(crate) fn findings(cx: &Cx) -> Rc<Findings> {
    if let Some(found) = cx.run.cfg_findings.borrow().get(&cx.file) {
        return found.clone();
    }

    let found = Rc::new(pass(cx));

    cx.run
        .cfg_findings
        .borrow_mut()
        .insert(cx.file, found.clone());
    found
}

fn pass(cx: &Cx) -> Findings {
    let mut found = Findings::default();
    let Some(facts) = cx.compiler.ed.facts() else {
        return found;
    };
    let summaries = &*cx.run.summaries(cx.compiler);
    let started = jaic::memory_limit::tally();
    let bodies = Bodies::new(cx, facts);
    let on = |rule: &super::RuleInfo| cx.rules.contains(&rule.name);
    let released = [
        &super::use_after_free::INFO,
        &super::double_free::INFO,
        &super::returned_local_address::INFO,
        &super::temp_storage_escape::INFO,
    ];
    let mut asked: Vec<_> = [
        (released.into_iter().any(on), Question::Released),
        (
            on(&super::pointer_lifetime::INFO),
            Question::Moved {
                elements: true,
            },
        ),
        (
            on(&super::pointer_into_resizable::INFO),
            Question::Moved {
                elements: false,
            },
        ),
    ]
    .into_iter()
    .filter(|&(on, _)| on)
    .map(|(_, question)| Asked::new(question))
    .collect();
    let iteration = on(&super::remove_in_for::INFO);

    'bodies: for body in &bodies.checked {
        if jaic::interrupt::should_stop() {
            break;
        }

        let procedure = Procedure::new(body, summaries);

        for asked in &mut asked {
            if asked.body(cx, &procedure).is_break() {
                break 'bodies;
            }
        }

        if iteration && iteration::body(cx, &procedure, &mut found.remove_in_for).is_break() {
            break;
        }
    }

    for asked in asked {
        if jacket_config::env::LIFETIME_STATS.is_set() {
            asked.print(cx, &bodies);
        }

        match asked.question {
            Question::Released => found.resources = asked.released.sorted(),
            Question::Moved {
                elements: true,
            } => found.pointer_lifetime = asked.moved,
            Question::Moved {
                elements: false,
            } => found.pointer_into_resizable = asked.moved,
        }
    }

    ALLOCATIONS.fetch_add(
        jaic::memory_limit::tally().since(started).allocations,
        std::sync::atomic::Ordering::Relaxed,
    );
    found
}

/// One question put to every candidate in the procedures of a file.
struct Asked {
    question: Question,
    released: resources::Reports,
    moved: Vec<Finding>,
    cfgs: usize,
    bytes: usize,
    candidates: usize,
    /// Those proved quiet without a sweep, and the ends looked at for that.
    quiet: usize,
    checks: usize,
    /// Blocks the sweeps visited, over every candidate.
    visits: usize,
    rejected: BTreeMap<&'static str, usize>,
}

impl Asked {
    fn new(question: Question) -> Self {
        Self {
            question,
            released: resources::Reports::default(),
            moved: Vec::new(),
            cfgs: 0,
            bytes: 0,
            candidates: 0,
            quiet: 0,
            checks: 0,
            visits: 0,
            rejected: BTreeMap::new(),
        }
    }

    fn body<'a>(&mut self, cx: &Cx<'a>, procedure: &Procedure<'a>) -> ControlFlow<()> {
        let body = procedure.body;
        let built = procedure.built(cx);

        if jaic::interrupt::fired() {
            return ControlFlow::Break(());
        }

        self.cfgs += 1;
        self.bytes += body.vector_bytes();
        let mut places = built.places.clone();
        let exposures = match self.question {
            Question::Released => resources::exposed(
                cx,
                body,
                procedure.prepared(cx),
                procedure.summaries,
                &mut places,
            ),
            Question::Moved {
                ..
            } => moved::exposed(cx, procedure, &mut places),
        };
        let model = Model {
            built,
            places,
            exposures,
        };

        for (i, block) in built.blocks.iter().enumerate() {
            if jaic::interrupt::should_stop() {
                return ControlFlow::Break(());
            }

            if let Some(candidate) = Candidate::new(i, &block.op, self.question)
                && self.wants(cx, &model, &candidate)
            {
                self.follow(cx, body, &model, candidate);
            }
        }

        ControlFlow::Continue(())
    }

    /// Whether the question makes sense for `candidate` and its storage can be followed.
    fn wants(&mut self, cx: &Cx, model: &Model<'_>, candidate: &Candidate) -> bool {
        let Some(region) = candidate.region else {
            return true;
        };
        let load = matches!(model.built.blocks[candidate.block].op, Op::PointerLoad(..));
        let asked = match self.question {
            Question::Released => !model.built.covered[candidate.block],
            Question::Moved {
                elements,
            } => {
                (elements || resizable(cx, &model.places, region))
                    && (!load || model.built.index.grows(&model.built.blocks, region))
            }
        };

        if !asked {
            return false;
        }

        if let Some(reason) = model.rejects(region) {
            *self.rejected.entry(reason).or_default() += 1;
            return false;
        }

        true
    }

    fn follow(&mut self, cx: &Cx, body: &LifetimeBody, model: &Model<'_>, candidate: Candidate) {
        let mut sweep = Sweep::new(cx, model, candidate);

        match sweep.run(&mut self.visits, &mut self.checks) {
            Outcome::Unread => return,
            Outcome::Quiet => self.quiet += 1,
            Outcome::Swept(states) => match self.question {
                Question::Released => resources::emit(&sweep, body, &states, &mut self.released),
                Question::Moved {
                    ..
                } => moved::emit(&sweep, body, &states, &mut self.moved),
            },
        }

        self.candidates += 1;
    }

    fn print(&self, cx: &Cx, bodies: &Bodies<'_>) {
        let name = match self.question {
            Question::Released => "lifetime-resource-stats",
            Question::Moved {
                ..
            } => "lifetime-stats",
        };

        eprintln!(
            "{name} file={} bodies={} contracts={} cfgs={} candidates={} quiet={} quiet_checks={} sweep_blocks={} sidecar_bytes={} rejected={:?} rejected_candidates={:?}",
            cx.compiler.src.sources.get(cx.file).path,
            bodies.all,
            bodies.contracts,
            self.cfgs,
            self.candidates,
            self.quiet,
            self.checks,
            self.visits,
            self.bytes,
            rank(&bodies.rejected),
            rank(&self.rejected),
        );
    }
}

/// The most frequent first.
fn rank(counts: &BTreeMap<&'static str, usize>) -> Vec<(&'static str, usize)> {
    let mut pairs: Vec<_> = counts
        .iter()
        .map(|(&reason, &count)| (reason, count))
        .collect();

    pairs.sort_by_key(|&(reason, count)| (std::cmp::Reverse(count), reason));
    pairs
}

/// The procedures of a file that can be checked, and for the statistics, how many cannot.
struct Bodies<'a> {
    checked: Vec<&'a LifetimeBody>,
    all: usize,
    contracts: usize,
    rejected: BTreeMap<&'static str, usize>,
}

impl<'a> Bodies<'a> {
    fn new(cx: &Cx<'a>, facts: &'a IdeFacts) -> Self {
        let procs = &cx.compiler.pr.procs;
        let mut checked: Vec<_> = facts
            .lifetime_bodies_in(cx.file)
            .filter(|b| cx.checks(b.syntax.header.span.start as usize))
            .collect();
        let selected = checked.len();

        // Hash iteration order must not affect the order of diagnostics.
        checked.sort_by_key(|b| b.procedure.0);
        checked.retain(|body| {
            let proc = &procs[body.procedure.0 as usize];

            proc.body_state == BodyState::Done && std::sync::Arc::ptr_eq(&proc.lit, &body.syntax)
        });
        let mut out = Self {
            all: selected,
            contracts: 0,
            rejected: BTreeMap::new(),
            checked,
        };

        if !jacket_config::env::LIFETIME_STATS.is_set() {
            return out;
        }

        out.contracts = (procs.iter())
            .filter(|p| p.span.file == cx.file && !p.is_poly && !p.lit.has_body())
            .count();

        if selected > out.checked.len() {
            out.rejected
                .insert("failed-or-obsolete", selected - out.checked.len());
        }

        let ids: HashSet<_> = (cx.procs.iter())
            .flat_map(|site| cx.compiler.ide_procs_with_header(site.header.span).to_vec())
            .collect();

        for id in ids {
            let proc = &procs[id.0 as usize];

            if proc.is_poly
                || proc.is_macro
                || !proc.lit.has_body()
                || facts.lifetime_bodies.contains_key(&id)
            {
                continue;
            }

            out.all += 1;
            *(out.rejected)
                .entry(match proc.body_state {
                    BodyState::Done => "missing-sidecar",
                    BodyState::NotNeeded if proc.bindings.is_some() => {
                        "unselected-overload-instance"
                    }
                    _ => "failed-or-unchecked",
                })
                .or_default() += 1;
        }

        out
    }
}
