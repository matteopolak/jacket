//! Prove quiet candidates without a value-state fixed point when no observable kill exists.
use super::super::table::Table;
use super::super::tasks::Op as Task;
use super::{
    CfgOp, Cx, DEAD, HashMap, HashSet, LIVE, Model, Op, Origin, Span, UNKNOWN, VecDeque, kills,
    selected,
};

/// Candidate-independent operation sets, each found by what a candidate asks for, so that no
/// candidate reads the operations of the others. Unknown future resource operations stay with the
/// releases, where the authoritative kill predicate still decides them.
#[derive(Default)]
pub(super) struct Index {
    /// The blocks that observe each cell.
    observations: Table<usize>,
    /// The blocks that change each cell, or release through it.
    changes: Table<usize>,
    /// The blocks that release each region.
    regions: Table<usize>,
    /// The blocks that replace each place.
    replaces: Table<usize>,
    scope_ends: Table<u32>,
    barriers: Vec<usize>,
    exits: Vec<usize>,
    marks: Vec<usize>,
    /// Whether anything releases a value or a region.
    releases: bool,
    /// Every released call's span, for the spans a use may sit inside.
    frees: FreeSpans,
    /// The distinct task tokens, in the order their blocks appear.
    tokens: Vec<super::super::tasks::Token>,
    /// What is copied into each cell.
    sources: HashMap<usize, Vec<usize>>,
    /// The spans of the heap allocations seeding each cell.
    heap_seeds: HashMap<usize, Vec<Span>>,
    escaped: HashSet<usize>,
    retained: HashSet<usize>,
    temporary: Vec<usize>,
    statement: Vec<usize>,
    until: Vec<usize>,
}

/// Whether `op` releases what some value or region holds.
fn releases(op: &CfgOp) -> bool {
    matches!(
        op,
        CfgOp::Resource(
            Op::Free { .. } | Op::FreeRegion { .. } | Op::MayFree { .. } | Op::MayRegion { .. }
        )
    )
}

impl Index {
    pub(super) fn new(model: &Model) -> Self {
        let mut out = Self::default();
        let mut frees = Vec::new();

        for (i, block) in model.blocks.iter().enumerate() {
            out.releases |= releases(&block.op);

            match &block.op {
                CfgOp::Use(cell, _)
                | CfgOp::Resource(
                    Op::Read {
                        cell, ..
                    }
                    | Op::Free {
                        cell, ..
                    },
                ) => out.observe(*cell, i),
                CfgOp::Resource(Op::FreeRegion {
                    cell,
                    region,
                    ..
                }) => {
                    out.observe(*cell, i);
                    out.regions.add(*region, i);
                }
                CfgOp::Resource(
                    Op::Return {
                        cell, ..
                    }
                    | Op::Escape {
                        cell, ..
                    },
                ) => {
                    out.observe(*cell, i);
                    out.escaped.insert(*cell);
                }
                CfgOp::Task(Task::Start {
                    cells, ..
                }) => {
                    for &cell in cells {
                        out.observe(cell, i);
                    }

                    out.retained.extend(cells);
                }
                CfgOp::Copy(pairs) => {
                    for &(target, source) in pairs {
                        out.sources.entry(target).or_default().push(source);
                        out.change(target, i);
                    }
                }
                CfgOp::Borrow(target, ..)
                | CfgOp::ElementBorrow(target, ..)
                | CfgOp::PointerLoad(target, ..)
                | CfgOp::Define(target)
                | CfgOp::Resource(Op::Inherit {
                    target, ..
                }) => out.change(*target, i),
                CfgOp::Resource(Op::Seed {
                    cell,
                    origin,
                    span,
                    ..
                }) => {
                    out.change(*cell, i);

                    if matches!(origin, Origin::Heap) {
                        out.heap_seeds.entry(*cell).or_default().push(*span);
                    }
                }
                CfgOp::Replace(place) => {
                    out.replaces.add(*place, i);

                    for cell in selected(model, *place) {
                        out.change(cell, i);
                    }
                }
                CfgOp::Select(place) => {
                    for cell in selected(model, *place) {
                        out.change(cell, i);
                    }
                }
                CfgOp::Barrier => out.barriers.push(i),
                CfgOp::Resource(Op::MayFree {
                    cell, ..
                }) => out.change(*cell, i),
                CfgOp::Resource(Op::MayRegion {
                    region,
                    cells,
                    ..
                }) => {
                    out.regions.add(*region, i);

                    for &cell in cells {
                        out.change(cell, i);
                    }
                }
                CfgOp::Resource(Op::Mark(cell)) => {
                    out.marks.push(*cell);
                    out.change(*cell, i);
                }
                CfgOp::Resource(Op::ScopeEnd(scope, _)) => {
                    out.scope_ends.add(scope.0, i);
                }
                CfgOp::Resource(Op::StatementEnd(..)) => out.statement.push(i),
                CfgOp::Resource(
                    Op::Reset(..) | Op::MayReset(..) | Op::Restore(..) | Op::MayRestore(..),
                ) => out.temporary.push(i),
                CfgOp::Resource(Op::Advance(..) | Op::MayAdvance(..)) => out.until.push(i),
                CfgOp::Resource(Op::Exit) => out.exits.push(i),
                _ => {}
            }

            if let CfgOp::Task(
                Task::Start {
                    token, ..
                }
                | Task::End(token)
                | Task::MayEnd(token),
            ) = &block.op
                && !out.tokens.contains(token)
            {
                out.tokens.push(*token);
            }

            if let CfgOp::Resource(Op::Free {
                span,
                data: false,
                ..
            }) = &block.op
            {
                frees.push(*span);
            }
        }

        out.observations.sorted();
        out.changes.sorted();
        out.regions.sorted();
        out.replaces.sorted();
        out.scope_ends.sorted();
        out.frees = FreeSpans::new(frees);
        out
    }

    fn observe(&mut self, cell: usize, block: usize) {
        self.observations.add(cell, block);
    }

    fn change(&mut self, cell: usize, block: usize) {
        self.changes.add(cell, block);
    }

    /// The blocks that observe any of `cells`.
    pub(super) fn observations<'a>(
        &'a self,
        cells: impl IntoIterator<Item = &'a usize> + 'a,
    ) -> impl Iterator<Item = usize> + 'a {
        cells.into_iter().flat_map(|&c| self.observations.get(c))
    }

    /// The blocks that observe or change any of the `relevant` cells, or release `region`.
    fn own<'a>(
        &'a self,
        region: Option<usize>,
        relevant: &'a HashMap<usize, usize>,
    ) -> impl Iterator<Item = usize> + 'a {
        relevant
            .keys()
            .flat_map(|&c| self.observations.get(c).chain(self.changes.get(c)))
            .chain(region.into_iter().flat_map(|r| self.regions.get(r)))
    }

    /// The operations only a candidate of `kind` depends on.
    fn of_kind<'a>(&'a self, cx: &'a Cx, kind: Origin) -> Box<dyn Iterator<Item = usize> + 'a> {
        match kind {
            Origin::Heap | Origin::Incoming | Origin::Released => Box::new(std::iter::empty()),
            Origin::Temporary => Box::new(self.temporary.iter().copied()),
            // The ends of its scope and of every scope around it.
            Origin::Stack(scope) => Box::new(
                std::iter::successors(Some(scope), |s| {
                    cx.compiler
                        .ns
                        .scopes
                        .get(s.0 as usize)
                        .and_then(|s| s.parent)
                })
                .flat_map(|s| self.scope_ends.get(s.0)),
            ),
            Origin::Statement(_) => Box::new(self.statement.iter().copied()),
            Origin::Until(_) => Box::new(self.until.iter().copied()),
        }
    }

    /// Every block whose operation the dataflow of one candidate depends on.
    pub(super) fn touched<'a>(
        &'a self,
        cx: &'a Cx,
        model: &'a Model,
        kind: Origin,
        region: Option<usize>,
        relevant: &'a HashMap<usize, usize>,
        seed: usize,
    ) -> impl Iterator<Item = usize> + 'a {
        let replaced = region.into_iter().flat_map(|r| {
            std::iter::once(r)
                .chain(model.places.ancestors(r))
                .flat_map(|p| self.replaces.get(p))
        });
        // A stack value's storage also ends where the procedure does.
        let exits = matches!(kind, Origin::Stack(_)).then_some(&self.exits);

        std::iter::once(seed)
            .chain(self.own(region, relevant))
            .chain(replaced)
            .chain(self.of_kind(cx, kind))
            .chain(exits.into_iter().flatten().copied())
    }

    /// The blocks that only forget what cells hold, so change no state that holds nothing.
    pub(super) fn barriers(&self) -> &[usize] {
        &self.barriers
    }

    pub(super) fn frees(&self) -> &FreeSpans {
        &self.frees
    }

    pub(super) fn tokens(&self) -> &[super::super::tasks::Token] {
        &self.tokens
    }

    /// The cells that hold temporary-storage watermarks.
    pub(super) fn marks(&self) -> &[usize] {
        &self.marks
    }

    pub(super) fn sources(&self, cell: usize) -> &[usize] {
        self.sources.get(&cell).map_or(&[], Vec::as_slice)
    }

    pub(super) fn heap_seeds(&self, cell: usize) -> &[Span] {
        self.heap_seeds.get(&cell).map_or(&[], Vec::as_slice)
    }

    /// Without any applicable invalidation, a non-local region cannot produce a
    /// release diagnostic, regardless of its copy closure or retained borrowers.
    /// Local regions still need escape checks even when their storage stays live.
    pub(super) fn independent_quiet(&self, kind: Origin) -> bool {
        !self.releases
            && match kind {
                Origin::Heap | Origin::Incoming | Origin::Released => true,
                Origin::Until(_) => self.until.is_empty(),
                Origin::Stack(_) | Origin::Statement(_) | Origin::Temporary => false,
            }
    }

    pub(super) fn used(&self, relevant: &HashMap<usize, usize>) -> bool {
        relevant.keys().any(|&c| self.observations.contains(c))
    }
}

pub(super) fn observable(model: &Model) -> Vec<bool> {
    let mut incoming = vec![Vec::new(); model.blocks.len()];

    for (from, block) in model.blocks.iter().enumerate() {
        for &to in &block.next {
            incoming[to].push(from);
        }
    }

    let mut queue: VecDeque<_> = model
        .blocks
        .iter()
        .enumerate()
        .filter_map(|(i, b)| {
            matches!(
                b.op,
                CfgOp::Use(..)
                    | CfgOp::Task(Task::Start { .. })
                    | CfgOp::Resource(Op::Read { .. } | Op::Free { .. } | Op::FreeRegion { .. })
            )
            .then_some(i)
        })
        .collect();
    let mut reachable = vec![false; model.blocks.len()];

    while let Some(i) = queue.pop_front() {
        if !reachable[i] {
            reachable[i] = true;
            queue.extend(&incoming[i]);
        }
    }

    reachable
}

pub(super) fn quiet(
    cx: &Cx,
    model: &Model,
    (kind, region): (Origin, Option<usize>),
    relevant: &HashMap<usize, usize>,
    observable: &[bool],
    operations: &Index,
    checks: &mut usize,
) -> bool {
    let index = |cell| relevant.get(&cell).copied();
    let local = matches!(
        kind,
        Origin::Stack(_) | Origin::Statement(_) | Origin::Temporary
    );
    let escapes = relevant.keys().any(|c| operations.escaped.contains(c));
    let retained = relevant.keys().any(|c| operations.retained.contains(c));

    if local && escapes || retained && matches!(kind, Origin::Stack(_)) {
        return false;
    }

    // This state includes every possible live alias and every pre-birth watermark. If even
    // it cannot be killed, no concrete state in the existing solver can be killed either.
    let width = relevant.len();
    let mut possible = vec![LIVE; width * 2 + 1];

    possible[width..width * 2].fill(DEAD);
    possible[width * 2] = UNKNOWN;
    // Only a release through the candidate's own values or region, and what its kind of origin
    // ends at, can kill it.
    let released = operations
        .own(region, relevant)
        .filter(|&i| releases(&model.blocks[i].op));

    !released.chain(operations.of_kind(cx, kind)).any(|i| {
        *checks += 1;

        let CfgOp::Resource(op) = &model.blocks[i].op else {
            unreachable!()
        };

        // A terminal release cannot be observed by this closure. Return/store and
        // asynchronous observations are guarded separately because they outlive uses.
        if !escapes && !retained && !model.blocks[i].next.iter().any(|&next| observable[next]) {
            return false;
        }

        if matches!(op, Op::ScopeEnd(..) | Op::StatementEnd(..)) && !observable[i] && !retained {
            return false;
        }

        kills(cx, op, kind, region, &possible, &index)
    })
}

/// An allocation result's immediate self-load is already covered by its fresh seed.
/// Giving that load a second, incoming region would merge successive loop generations.
pub(super) fn covered_loads(model: &Model) -> Vec<bool> {
    let mut incoming = vec![0usize; model.blocks.len()];

    for block in model.blocks.iter() {
        for &to in &block.next {
            incoming[to] += 1;
        }
    }

    let mut covered = vec![false; model.blocks.len()];

    for (i, pair) in model.blocks.windows(2).enumerate() {
        if let CfgOp::Resource(Op::Seed {
            cell,
            origin: Origin::Heap | Origin::Temporary,
            possible: false,
            ..
        }) = pair[0].op
            && pair[0].next.as_slice() == [i + 1]
            && incoming[i + 1] == 1
            && matches!(pair[1].op, CfgOp::PointerLoad(target, source, ..) if target == cell && source == cell)
        {
            covered[i + 1] = true;
        }
    }

    covered
}

/// The spans of released calls, queried for a span one of them contains.
#[derive(Default)]
pub(super) struct FreeSpans {
    /// Sorted by file and start, with the greatest end seen so far in the same file.
    spans: Vec<(u32, u32, u32)>,
}

impl FreeSpans {
    fn new(mut spans: Vec<Span>) -> Self {
        spans.sort_unstable_by_key(|s| (s.file.0, s.start));
        let mut widest = 0;
        let mut file = None;

        Self {
            spans: spans
                .into_iter()
                .map(|s| {
                    if file != Some(s.file.0) {
                        file = Some(s.file.0);
                        widest = 0;
                    }

                    widest = widest.max(s.end);
                    (s.file.0, s.start, widest)
                })
                .collect(),
        }
    }

    /// Whether some released call's span contains `inner`.
    pub(super) fn contain(&self, inner: Span) -> bool {
        let before = self
            .spans
            .partition_point(|&(file, start, _)| (file, start) <= (inner.file.0, inner.start));

        before > 0 && {
            let (file, _, widest) = self.spans[before - 1];
            file == inner.file.0 && widest >= inner.end
        }
    }
}
