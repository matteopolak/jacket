//! The blocks of one CFG, filed by what a candidate asks for, so that no candidate reads the
//! operations of the others.
use std::collections::VecDeque;

use jaic::fxhash::{HashMap, HashSet};
use jaic::source::Span;

use super::effects::{Effect, Question, What, Who};
use super::sweep::{Candidate, under};
use super::table::Table;
use super::{Block, Cells, Cx, Op, Origin, Places, tasks};

#[derive(Default)]
pub(super) struct Index {
    /// The blocks that read each cell, for a candidate that asks whether its storage moved, and
    /// for one that asks whether it was released.
    reads: [Table<usize>; 2],
    /// The blocks that change each cell, or may release through it.
    changes: Table<usize>,
    /// The blocks that end something of each region.
    regions: Table<usize>,
    /// The blocks that replace or reach each place, and so every region under it.
    places: Table<usize>,
    scopes: Table<u32>,
    /// The blocks that may forget what every cell holds, and change no state that holds nothing:
    /// barriers, and replacements through places that are not resolved.
    pub(super) clearing: Vec<usize>,
    exits: Vec<usize>,
    /// The cells that hold temporary-storage watermarks.
    pub(super) marks: Vec<usize>,
    /// Whether anything releases a value or what a place owns.
    releases: bool,
    /// Every released call's span, for the spans a use may sit inside.
    pub(super) frees: FreeSpans,
    /// The distinct task tokens, in the order their blocks appear.
    pub(super) tokens: Vec<tasks::Token>,
    /// What is copied into each cell.
    sources: HashMap<usize, Vec<usize>>,
    /// The spans of the heap allocations seeding each cell.
    heap_seeds: HashMap<usize, Vec<Span>>,
    /// The cells whose values leave the procedure, and those a borrower is started with.
    escaped: HashSet<usize>,
    retained: HashSet<usize>,
    temporary: Vec<usize>,
    statement: Vec<usize>,
    until: Vec<usize>,
    /// Whether a value read, freed or lent to a borrower lies ahead of each block.
    observable: Vec<bool>,
}

fn side(question: Question) -> usize {
    usize::from(question == Question::Released)
}

impl Index {
    pub(super) fn new(blocks: &[Block], places: &Places, cells: &Cells) -> Self {
        let mut out = Self {
            observable: observable(blocks),
            ..Self::default()
        };
        let mut frees = Vec::new();

        for (i, block) in blocks.iter().enumerate() {
            for (who, effect) in block.op.effects() {
                out.file(i, who, effect, (places, cells));
            }

            match &block.op {
                Op::Seed {
                    cell,
                    origin: Origin::Heap,
                    span,
                    ..
                } => out.heap_seeds.entry(*cell).or_default().push(*span),
                Op::Return {
                    cell, ..
                }
                | Op::Escape {
                    cell, ..
                } => {
                    out.escaped.insert(*cell);
                }
                Op::Exit => out.exits.push(i),
                Op::End(end)
                    if end.sure && matches!(&end.what, What::Value(release) if !release.data) =>
                {
                    frees.push(end.span);
                }
                _ => {}
            }
        }

        for table in
            out.reads
                .iter_mut()
                .chain([&mut out.changes, &mut out.regions, &mut out.places])
        {
            table.sorted();
        }

        out.scopes.sorted();
        out.frees = FreeSpans::new(frees);
        out
    }

    fn file(&mut self, i: usize, who: Who, effect: Effect<'_>, (places, cells): (&Places, &Cells)) {
        match effect {
            Effect::Reads(read) => {
                for question in [
                    Question::Moved {
                        elements: true,
                    },
                    Question::Released,
                ] {
                    if who.asks(question) {
                        for &cell in read {
                            self.reads[side(question)].add(cell, i);
                        }
                    }
                }
            }
            Effect::Starts(cell, _)
            | Effect::Loads(cell, _)
            | Effect::Forgets(cell)
            | Effect::Displaces(cell) => {
                self.changes.add(cell, i);
            }
            Effect::Copies(pairs) => {
                for &(target, source) in pairs {
                    self.changes.add(target, i);
                    self.sources.entry(target).or_default().push(source);
                }
            }
            Effect::ForgetsUnder(place) => {
                for cell in under(places, cells, place) {
                    self.changes.add(cell, i);
                }
            }
            Effect::Renews(place) => {
                self.places.add(place, i);

                // A replacement through an unresolved place may replace anything.
                if places.unresolved(place) {
                    self.clearing.push(i);
                }
            }
            Effect::ForgetsAll => self.clearing.push(i),
            Effect::Marks(cell) => {
                self.marks.push(cell);
                self.changes.add(cell, i);
            }
            Effect::Borrower(op) => {
                self.retained.extend(op.borrowed());

                if !self.tokens.contains(&op.token()) {
                    self.tokens.push(op.token());
                }
            }
            Effect::Ends(end) => {
                self.releases |= !end.what.cells().is_empty();

                if !end.sure {
                    for &cell in end.what.cells() {
                        self.changes.add(cell, i);
                    }
                }

                match &end.what {
                    What::Buffer(region)
                    | What::Elements(region, _)
                    | What::Owned {
                        region, ..
                    } => self.regions.add(*region, i),
                    What::Reachable(place) => self.places.add(*place, i),
                    What::Value(_) => {}
                    What::Temporary | What::Since(_) => self.temporary.push(i),
                    What::Until(_) => self.until.push(i),
                    What::Scope(scope) => self.scopes.add(scope.0, i),
                    What::Statement(_) => self.statement.push(i),
                }
            }
        }
    }

    /// The blocks that read any of `cells`, for a candidate that asks `question`.
    pub(super) fn reads<'a>(
        &'a self,
        question: Question,
        cells: impl IntoIterator<Item = &'a usize> + 'a,
    ) -> impl Iterator<Item = usize> + 'a {
        cells
            .into_iter()
            .flat_map(move |&c| self.reads[side(question)].get(c))
    }

    /// The blocks that say something about `region`, or replace a place it is under.
    fn above<'a>(
        &'a self,
        places: &'a Places,
        region: Option<usize>,
    ) -> impl Iterator<Item = usize> + 'a {
        region.into_iter().flat_map(move |region| {
            std::iter::once(region)
                .chain(places.ancestors(region))
                .flat_map(|p| self.places.get(p))
                .chain(self.regions.get(region))
        })
    }

    /// The ends that only a candidate of this origin depends on.
    fn of_origin<'a>(&'a self, cx: &'a Cx, origin: Origin) -> Box<dyn Iterator<Item = usize> + 'a> {
        match origin {
            Origin::Heap | Origin::Incoming | Origin::Released => Box::new(std::iter::empty()),
            Origin::Temporary => Box::new(self.temporary.iter().copied()),
            // The ends of its scope and of every scope around it.
            Origin::Stack(scope) => Box::new(
                std::iter::successors(Some(scope), |s| {
                    let scope = cx.compiler.ns.scopes.get(s.0 as usize)?;

                    scope.parent
                })
                .flat_map(|s| self.scopes.get(s.0)),
            ),
            Origin::Statement(_) => Box::new(self.statement.iter().copied()),
            Origin::Until(_) => Box::new(self.until.iter().copied()),
        }
    }

    /// Every block whose operation the dataflow of `candidate` depends on.
    pub(super) fn touched<'a>(
        &'a self,
        cx: &'a Cx,
        places: &'a Places,
        candidate: &Candidate,
        relevant: &'a HashMap<usize, usize>,
    ) -> impl Iterator<Item = usize> + 'a {
        // A stack value's storage also ends where the procedure does.
        let exits = matches!(candidate.origin, Origin::Stack(_)).then_some(&self.exits);
        let reads = &self.reads[side(candidate.question)];

        std::iter::once(candidate.block)
            .chain(
                relevant
                    .keys()
                    .flat_map(move |&c| reads.get(c).chain(self.changes.get(c))),
            )
            .chain(self.above(places, candidate.region))
            .chain(self.of_origin(cx, candidate.origin))
            .chain(exits.into_iter().flatten().copied())
    }

    /// Whether `region`'s buffer is certain to be allocated again somewhere.
    pub(super) fn grows(&self, blocks: &[Block], region: usize) -> bool {
        self.regions.get(region).any(|i| {
            matches!(&blocks[i].op, Op::End(end) if end.sure && matches!(end.what, What::Buffer(_)))
        })
    }

    /// Where the pointer in `cell` was allocated, when one allocation alone is copied there.
    pub(super) fn allocation_site(&self, cell: usize) -> Option<Span> {
        let &[from] = self.sources.get(&cell)?.as_slice() else {
            return None;
        };
        let &[site] = self.heap_seeds.get(&from)?.as_slice() else {
            return None;
        };

        Some(site)
    }

    /// Without any applicable end, a pointer to storage of another procedure cannot dangle,
    /// whatever it is copied to. Storage of this one still needs its escapes checked.
    pub(super) fn never_ends(&self, candidate: &Candidate) -> bool {
        candidate.question == Question::Released
            && !self.releases
            && match candidate.origin {
                Origin::Heap | Origin::Incoming | Origin::Released => true,
                Origin::Until(_) => self.until.is_empty(),
                Origin::Stack(_) | Origin::Statement(_) | Origin::Temporary => false,
            }
    }

    /// Proves a candidate quiet without a sweep: no end that is followed by a read could end it
    /// even if every cell held it. `ends` decides that for one end.
    pub(super) fn quiet(
        &self,
        cx: &Cx,
        (blocks, places): (&[Block], &Places),
        candidate: &Candidate,
        relevant: &HashMap<usize, usize>,
        checks: &mut usize,
        ends: impl Fn(&super::effects::End) -> bool,
    ) -> bool {
        let released = candidate.question == Question::Released;
        let any = |cells: &HashSet<usize>| released && relevant.keys().any(|c| cells.contains(c));
        let (escapes, retained) = (any(&self.escaped), any(&self.retained));
        let frame = matches!(candidate.origin, Origin::Stack(_) | Origin::Statement(_));

        if escapes && (frame || matches!(candidate.origin, Origin::Temporary))
            || retained && matches!(candidate.origin, Origin::Stack(_))
        {
            return false;
        }

        // Only a release through the candidate's own values or region, and what its kind of
        // origin ends at, can end it.
        !self.touched(cx, places, candidate, relevant).any(|i| {
            let Op::End(end) = &blocks[i].op else {
                return false;
            };

            *checks += 1;

            // A last release cannot be observed by this closure. Return, store and
            // asynchronous observations are guarded separately because they outlive uses.
            if !escapes && !retained && !blocks[i].next.iter().any(|&next| self.observable[next]) {
                return false;
            }

            if matches!(end.what, What::Scope(_) | What::Statement(_))
                && !self.observable[i]
                && !retained
            {
                return false;
            }

            ends(end)
        })
    }
}

/// For each block, whether one that observes a value can still be reached.
fn observable(blocks: &[Block]) -> Vec<bool> {
    let mut incoming = vec![Vec::new(); blocks.len()];

    for (from, block) in blocks.iter().enumerate() {
        for &to in &block.next {
            incoming[to].push(from);
        }
    }

    let mut queue: VecDeque<_> = blocks
        .iter()
        .enumerate()
        .filter(|(_, b)| {
            !matches!(b.op, Op::Return { .. } | Op::Escape { .. })
                && (b.op.effects())
                    .any(|(_, effect)| matches!(effect, Effect::Reads(cells) if !cells.is_empty()))
        })
        .map(|(i, _)| i)
        .collect();
    let mut reachable = vec![false; blocks.len()];

    while let Some(i) = queue.pop_front() {
        if !std::mem::replace(&mut reachable[i], true) {
            queue.extend(&incoming[i]);
        }
    }

    reachable
}

/// For each block, whether it is an allocation result's immediate load of itself, which the
/// fresh seed already covers. A second, incoming region for it would merge the generations of
/// a loop's iterations.
pub(super) fn covered_loads(blocks: &[Block]) -> Vec<bool> {
    let mut incoming = vec![0usize; blocks.len()];

    for &to in blocks.iter().flat_map(|b| &b.next) {
        incoming[to] += 1;
    }

    let mut covered = vec![false; blocks.len()];

    for (i, pair) in blocks.windows(2).enumerate() {
        covered[i + 1] = matches!(pair[0].op, Op::Seed {
            cell,
            origin: Origin::Heap | Origin::Temporary,
            possible: false,
            ..
        } if matches!(pair[1].op, Op::PointerLoad(target, source, ..) if target == cell && source == cell))
            && pair[0].next.as_slice() == [i + 1]
            && incoming[i + 1] == 1;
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
