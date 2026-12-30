//! The one dataflow of the lifetime rules. It follows one pointer from where its life starts
//! through every copy, and says at each block whether it still points at what it did.
//!
//! A cell's state joins what it can hold there: only a sole `DEAD` is a must proof.
use std::collections::VecDeque;

use jaic::fxhash::HashMap;
use jaic::source::Span;

use super::effects::{Effect, End, Only, Question, What};
use super::region::States;
use super::tasks::{Op as Task, Token};
use super::{Built, Cell, Cells, Cx, Op, Origin, Part, Places, Projection, Selector, inside};
use crate::rules::lifetime_movement::{invalidates, possibly_invalidates};

pub(super) const UNKNOWN: u8 = 1;
pub(super) const LIVE: u8 = 2;
pub(super) const DEAD: u8 = 4;
/// Alive, but at an element nobody can tell.
pub(super) const DISPLACED: u8 = 8;

/// The cells of `place` and of everything under it.
pub(super) fn under<'a>(
    places: &'a Places,
    cells: &'a Cells,
    place: usize,
) -> impl Iterator<Item = usize> + 'a {
    std::iter::once(place)
        .chain(places.descendants(place))
        .filter_map(|p| cells.ids.get(&Cell::Place(p)).copied())
}

/// A pointer to follow: the block its life starts at, and what could end it.
#[derive(Clone, Copy)]
pub(super) struct Candidate {
    pub(super) block: usize,
    pub(super) question: Question,
    pub(super) cell: usize,
    pub(super) origin: Origin,
    pub(super) span: Span,
    /// The place whose storage it points into, when that is known.
    pub(super) region: Option<usize>,
    pub(super) part: Part,
}

impl Candidate {
    pub(super) fn new(block: usize, op: &Op, question: Question) -> Option<Self> {
        let released = question == Question::Released;
        let (cell, origin, span, region, part) = match *op {
            Op::Borrow(ref b) if !released || !matches!(b.part, Part::Entry(_)) => {
                (b.cell, Origin::Incoming, b.span, Some(b.region), b.part)
            }
            Op::PointerLoad(cell, _, region, span) => {
                (cell, Origin::Incoming, span, Some(region), Part::Whole)
            }
            Op::Seed {
                cell,
                origin,
                span,
                ..
            } if released => (cell, origin, span, None, Part::Whole),
            _ => return None,
        };

        Some(Self {
            block,
            question,
            cell,
            origin,
            span,
            region,
            part,
        })
    }

    fn only(&self) -> Option<Only> {
        match (self.part, self.origin) {
            (Part::Entry(_), _) => Some(Only::Entry),
            (_, Origin::Released) => Some(Only::Data),
            _ => None,
        }
    }

    /// Whether each execution of its start makes new storage.
    fn fresh(&self) -> bool {
        matches!(
            self.origin,
            Origin::Heap | Origin::Temporary | Origin::Released
        )
    }

    fn element(&self) -> Option<(Selector, Option<i128>)> {
        match self.part {
            Part::Whole => None,
            Part::Element(selector, length) => Some((selector, length)),
            Part::Entry(selector) => Some((selector, None)),
        }
    }
}

/// What holds the value a cell had, before one operation.
pub(super) enum Before {
    /// This cell, by its place in a state.
    Cell(usize),
    /// The candidate's start, which also takes over what this cell held when it is a load.
    Start(Option<usize>),
    /// Nothing the sweep follows.
    Nothing,
}

/// One candidate, with the cells it can reach. A state has an entry for each of those cells;
/// for temporary storage then a mark for each (`DEAD` for a watermark older than the
/// candidate) and whether the candidate was born; then one for each task token.
pub(super) struct Sweep<'a> {
    pub(super) cx: &'a Cx<'a>,
    pub(super) built: &'a Built,
    pub(super) candidate: Candidate,
    pub(super) relevant: HashMap<usize, usize>,
    pub(super) tokens: HashMap<Token, usize>,
    exposed: Vec<usize>,
    strict: bool,
}

/// What came of following a candidate.
pub(super) enum Outcome<'a> {
    /// Nothing reads it.
    Unread,
    /// Nothing that is read later could end it.
    Quiet,
    Swept(States<'a>),
}

impl<'a> Sweep<'a> {
    pub(super) fn new(cx: &'a Cx<'a>, built: &'a Built, candidate: Candidate) -> Self {
        Self {
            cx,
            built,
            candidate,
            relevant: HashMap::default(),
            tokens: HashMap::default(),
            exposed: Vec::new(),
            strict: cx.lifetime_mode == jacket_config::LifetimeMode::Strict,
        }
    }

    /// Where a cell is in a state, if the candidate can reach it.
    pub(super) fn at(&self, cell: usize) -> Option<usize> {
        self.relevant.get(&cell).copied()
    }

    fn temporary(&self) -> bool {
        matches!(self.candidate.origin, Origin::Temporary)
    }

    /// How far each cell's mark is from its value.
    fn marks(&self) -> usize {
        if self.temporary() {
            self.relevant.len()
        } else {
            0
        }
    }

    fn first_token(&self) -> usize {
        self.relevant.len() + self.marks() + usize::from(self.temporary())
    }

    /// Follows the candidate over the CFG, adding the blocks it visits and the ends it checks.
    pub(super) fn run(&mut self, visits: &mut usize, checks: &mut usize) -> Outcome<'a> {
        let (built, candidate) = (self.built, self.candidate);
        let (blocks, index, graph) = (&built.blocks, &built.index, &built.graph);
        let question = candidate.question;

        if index.never_ends(&candidate) {
            return Outcome::Quiet;
        }

        self.reach();

        if index.reads(question, self.relevant.keys()).next().is_none() {
            return Outcome::Unread;
        }

        // Every possible live alias, and every watermark from before the birth.
        let mut possible = vec![LIVE; self.relevant.len()];

        possible.resize(self.first_token(), DEAD);

        if index.quiet(
            self.cx,
            (blocks, &self.built.places),
            &candidate,
            &self.relevant,
            checks,
            |end| self.ends(end, &possible).is_some(),
        ) {
            return Outcome::Quiet;
        }

        if question == Question::Released {
            let first = self.first_token();

            self.tokens = (index.tokens.iter().zip(first..))
                .map(|(&token, at)| (token, at))
                .collect();
        }

        self.expose();
        // Before the start every cell is unknown, which no operation changes, so the sweep
        // begins at the start and stops past the last read of its cells. Only a task token or a
        // temporary's watermark makes the states ahead of it differ from the entry's. A task's
        // state also changes at decisions, so with one the sweep visits every block.
        let touched = (self.tokens.is_empty())
            .then(|| index.touched(self.cx, &self.built.places, &candidate, &self.relevant));
        let scope = if self.tokens.is_empty() && !self.temporary() {
            graph.scope(
                blocks,
                candidate.block,
                index.reads(question, self.relevant.keys()),
                touched,
            )
        } else {
            graph.whole(touched)
        };
        let width = self.relevant.len();
        let (mut states, mut queue) =
            scope.begin(graph, vec![UNKNOWN; self.first_token() + self.tokens.len()]);
        // The state of the block being visited, reused from one block to the next.
        let mut state = Vec::new();
        let mut copied = Vec::new();

        while let Some(i) = queue.pop_front() {
            *visits += 1;
            state.clear();
            state.extend_from_slice(states.visited(i).unwrap());

            for effect in blocks[i].op.effects_on(question) {
                self.apply(i, effect, &mut state, &mut copied);
            }

            for &cell in &self.exposed {
                state[cell] = UNKNOWN;
            }

            let clearing: &[usize] = if state[..width].iter().all(|&v| v == UNKNOWN) {
                &[]
            } else {
                &built.clearing
            };

            for &next in &blocks[i].next {
                let Some(to) = scope.step(&mut states, next, clearing) else {
                    continue;
                };
                let completed = match blocks[i].op {
                    Op::Decision(_, yes, _, Some(token), _) if next == yes => {
                        self.tokens.get(&token)
                    }
                    _ => None,
                };
                let changed = if let Some(&at) = completed {
                    let mut outgoing = state.clone();

                    outgoing[at] = UNKNOWN;
                    states.join(to, &outgoing)
                } else {
                    states.join(to, &state)
                };

                if changed {
                    queue.push_back(to);
                }
            }
        }

        Outcome::Swept(states)
    }

    /// The cells the candidate can be copied to; the others need no state. A pointer loaded
    /// from memory is also in the place it was loaded from, and a temporary is compared with
    /// the watermarks.
    fn reach(&mut self) {
        let mut queue = VecDeque::from([self.candidate.cell]);

        if self.candidate.question == Question::Released
            && let Op::PointerLoad(_, source, ..) = self.built.blocks[self.candidate.block].op
        {
            queue.push_back(source);
        }

        if self.temporary() {
            queue.extend(&self.built.index.marks);
        }

        while let Some(cell) = queue.pop_front() {
            let next = self.relevant.len();

            if let std::collections::hash_map::Entry::Vacant(entry) = self.relevant.entry(cell) {
                entry.insert(next);
                queue.extend(&self.built.forward[cell]);
            }
        }
    }

    /// The cells other code can write behind the analysis' back.
    fn expose(&mut self) {
        let built = self.built;
        let moved = self.candidate.question != Question::Released;

        if !moved && built.exposures.is_empty() {
            return;
        }

        self.exposed = (self.relevant.iter())
            .filter(|&(&cell, _)| match built.cells.values[cell] {
                Cell::Place(p) => moved && built.places.unresolved(p) || built.exposed(p),
                Cell::Value(_) => false,
            })
            .map(|(_, &at)| at)
            .collect();
    }

    fn apply(
        &self,
        block: usize,
        effect: Effect<'_>,
        state: &mut [u8],
        copied: &mut Vec<(usize, u8, u8)>,
    ) {
        let seed = block == self.candidate.block;
        let width = self.relevant.len();
        let marks = self.marks();
        let released = self.candidate.question == Question::Released;

        match effect {
            Effect::Starts(_, only) if only.is_some() && only != self.candidate.only() => {}
            Effect::Starts(cell, _) => {
                if seed && self.candidate.fresh() {
                    // Each execution creates a new generation. Retain already-dead aliases,
                    // but do not make old live aliases refer to this fresh allocation.
                    for value in &mut state[..width] {
                        *value = (*value & DEAD) | UNKNOWN;
                    }

                    state[width..width + marks].fill(DEAD);
                    state[self.first_token()..].fill(UNKNOWN);
                }

                if let Some(at) = self.at(cell) {
                    state[at] = match self.built.blocks[block].op {
                        _ if !seed => UNKNOWN,
                        Op::Seed {
                            possible: true, ..
                        } => LIVE | UNKNOWN,
                        _ => LIVE,
                    };
                }

                if seed && self.temporary() {
                    state[width + marks] = LIVE;
                }
            }
            Effect::Loads(target, source) => {
                let from = self.at(source);
                let mut value = from.map_or(UNKNOWN, |s| state[s]);

                if released && value & DEAD != 0 && self.selects(source) {
                    value |= UNKNOWN;
                }

                if seed && released && value == UNKNOWN {
                    value = LIVE;
                } else if seed && !released && value & UNKNOWN != 0 {
                    value = (value & !UNKNOWN) | LIVE;
                }

                if let Some(at) = self.at(target) {
                    state[at] = value;

                    if seed
                        && released
                        && let Some(from) = from
                    {
                        state[from] = value;
                    }
                }
            }
            Effect::Copies(pairs) => {
                copied.clear();
                copied.extend(pairs.iter().filter_map(|&(target, source)| {
                    let source = self.at(source);

                    Some((
                        self.at(target)?,
                        source.map_or(UNKNOWN, |s| state[s]),
                        source.map_or(UNKNOWN, |s| state[s + marks]),
                    ))
                }));

                for &(target, value, mark) in &*copied {
                    state[target] = value;

                    if marks > 0 {
                        state[target + marks] = mark;
                    }
                }
            }
            Effect::Forgets(cell) => {
                if let Some(at) = self.at(cell) {
                    state[at] = UNKNOWN;
                }
            }
            Effect::ForgetsUnder(place) => {
                for cell in under(&self.built.places, &self.built.cells, place) {
                    if let Some(at) = self.at(cell) {
                        state[at] = UNKNOWN;
                    }
                }
            }
            Effect::ForgetsAll => state[..width].fill(UNKNOWN),
            Effect::Renews(place) => match self.renewal(place) {
                Renewal::Region => {
                    for value in &mut state[..width] {
                        *value = (*value & DEAD)
                            | if *value & !DEAD != 0 {
                                UNKNOWN
                            } else {
                                0
                            };
                    }
                }
                Renewal::Anything => state[..width].fill(UNKNOWN),
                Renewal::Other => {}
            },
            Effect::Displaces(cell) => {
                if self.candidate.element().is_some()
                    && let Some(at) = self.at(cell)
                    && state[at] & LIVE != 0
                {
                    state[at] = (state[at] & !LIVE) | DISPLACED;
                }
            }
            Effect::Ends(end) => {
                if let Some(becomes) = self.ends(end, state) {
                    let living = self.living(end);

                    for value in &mut state[..width] {
                        if *value & living != 0 {
                            *value |= becomes;

                            if end.sure {
                                *value &= !living | becomes;
                            }
                        }
                    }
                }
            }
            Effect::Marks(cell) => {
                if marks > 0
                    && let Some(at) = self.at(cell)
                {
                    state[at + marks] = if state[width + marks] == UNKNOWN {
                        DEAD
                    } else {
                        LIVE
                    };
                }
            }
            Effect::Borrower(op) => self.borrow(op, state),
            Effect::Reads(_) => {}
        }
    }

    /// Whether a load from `source` can read another element than the last one did. That keeps
    /// a dead possibility for strict mode without making an unknown element a must alias.
    fn selects(&self, source: usize) -> bool {
        matches!(self.built.cells.values[source], Cell::Place(place)
            if self.built.places.paths[place].1.iter().any(|p| matches!(p, Projection::DynamicElement(_))))
    }

    fn renewal(&self, place: usize) -> Renewal {
        let places = &self.built.places;
        let Some(region) = self.candidate.region else {
            return Renewal::Other;
        };

        if places.contains(place, region) {
            Renewal::Region
        } else if self.candidate.question != Question::Released
            && places.unresolved(place)
            && places.paths[place].0 != places.paths[region].0
        {
            Renewal::Anything
        } else {
            Renewal::Other
        }
    }

    fn borrow(&self, op: &Task, state: &mut [u8]) {
        let Some(&at) = self.tokens.get(&op.token()) else {
            return;
        };

        state[at] = match op {
            Task::End(_) => UNKNOWN,
            Task::MayEnd(_) => state[at] | UNKNOWN,
            Task::Start {
                cells,
                possible,
                ..
            } => {
                let held = |alive: &dyn Fn(u8) -> bool| {
                    cells
                        .iter()
                        .any(|&c| self.at(c).is_some_and(|c| alive(state[c])))
                };

                if !possible && held(&|v| v == LIVE) {
                    LIVE
                } else if self.strict && held(&|v| v & LIVE != 0) {
                    UNKNOWN | LIVE
                } else {
                    UNKNOWN
                }
            }
        };
    }

    /// Which values `end` finds alive. A sure move of elements says nothing of one that is
    /// already displaced.
    pub(super) fn living(&self, end: &End) -> u8 {
        if matches!(end.what, What::Elements(..)) && end.sure {
            LIVE
        } else {
            LIVE | DISPLACED
        }
    }

    /// What a live value becomes at `end`, if that ends what the candidate points at.
    pub(super) fn ends(&self, end: &End, state: &[u8]) -> Option<u8> {
        let Candidate {
            origin,
            region,
            question,
            ..
        } = self.candidate;

        if !end.sure && !self.strict || !end.what.who().asks(question) {
            return None;
        }

        // Storage of this procedure's own frame is not freed through a pointer to it.
        let frame = matches!(origin, Origin::Stack(_) | Origin::Statement(_));
        let held = |cell: &usize| {
            self.at(*cell).is_some_and(|c| {
                if self.strict {
                    state[c] & LIVE != 0
                } else {
                    state[c] == LIVE
                }
            })
        };
        let over = match &end.what {
            What::Buffer(array) => region == Some(*array),
            What::Reachable(place) => region.is_some_and(|r| self.built.places.contains(*place, r)),
            What::Elements(array, mutation) => {
                let (selector, length) = self.candidate.element()?;

                if region != Some(*array)
                    || question
                        != (Question::Moved {
                            elements: true,
                        })
                {
                    return None;
                }

                if !end.sure {
                    possibly_invalidates(**mutation, selector, length)
                } else if invalidates(**mutation, selector, length) {
                    true
                } else if matches!(selector, Selector::Last | Selector::CountDelta(_)) {
                    return Some(DISPLACED);
                } else {
                    false
                }
            }
            What::Value(release) => {
                !frame
                    && (!release.data || matches!(origin, Origin::Released))
                    && held(&release.cell)
            }
            What::Owned {
                region: owner,
                cells,
                ..
            } => (end.sure || !frame) && (region == Some(*owner) || cells.iter().any(held)),
            What::Temporary => self.temporary(),
            What::Since(mark) => {
                self.temporary()
                    && self.at(*mark).is_some_and(|c| {
                        let mark = state[c + self.marks()];

                        if end.sure {
                            mark == DEAD
                        } else {
                            mark & DEAD != 0
                        }
                    })
            }
            What::Until(proc) => matches!(origin, Origin::Until(id) if id == *proc),
            What::Scope(parent) => {
                matches!(origin, Origin::Stack(child) if inside(self.cx, child, *parent))
            }
            What::Statement(span) => {
                matches!(origin, Origin::Statement(at) if super::contains(*span, at))
            }
        };

        over.then_some(DEAD)
    }

    /// The table read backwards: what held the value of the cell at `at` before `block`. A dead
    /// value outlasts the renewal of its storage, and one that is `alive` does not.
    pub(super) fn before(&self, block: usize, at: usize, alive: bool) -> Before {
        let seed = block == self.candidate.block;
        let released = self.candidate.question == Question::Released;
        let own = |cell: usize| self.at(cell) == Some(at);
        let from = |source: usize| self.at(source).map_or(Before::Nothing, Before::Cell);

        for effect in self.built.blocks[block]
            .op
            .effects_on(self.candidate.question)
        {
            match effect {
                Effect::Starts(cell, only)
                    if own(cell) && (only.is_none() || only == self.candidate.only()) =>
                {
                    return if seed {
                        Before::Start(None)
                    } else {
                        Before::Nothing
                    };
                }
                Effect::Starts(..) if seed && alive && self.candidate.fresh() => {
                    return Before::Nothing;
                }
                Effect::Renews(place) => match self.renewal(place) {
                    Renewal::Region if alive => return Before::Nothing,
                    Renewal::Anything => return Before::Nothing,
                    _ => {}
                },
                // The place the candidate is loaded from holds it too.
                Effect::Loads(target, source)
                    if seed && (own(target) || released && own(source)) =>
                {
                    return Before::Start(self.at(source));
                }
                Effect::Loads(target, source) if own(target) => return from(source),
                Effect::Copies(pairs) => {
                    if let Some(&(_, source)) = pairs.iter().find(|(target, _)| own(*target)) {
                        return from(source);
                    }
                }
                Effect::Forgets(cell) if own(cell) => return Before::Nothing,
                Effect::ForgetsUnder(place)
                    if under(&self.built.places, &self.built.cells, place).any(own) =>
                {
                    return Before::Nothing;
                }
                Effect::ForgetsAll => return Before::Nothing,
                _ => {}
            }
        }

        Before::Cell(at)
    }
}

/// What replacing a place means for the candidate.
enum Renewal {
    /// Its region is other storage now.
    Region,
    /// Any cell may hold something else now.
    Anything,
    Other,
}
