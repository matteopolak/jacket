//! The blocks one candidate's dataflow has to visit.
//!
//! A candidate only changes state after it is seeded, and only matters up to the last block
//! that observes one of its cells. Every other block carries the entry state unchanged, so a
//! sweep over the whole CFG for each candidate costs quadratic time in the body's size. Between
//! those, a sweep passes over every stretch no operation of the candidate is in (see [`spine`]).
use std::cell::RefCell;
use std::collections::VecDeque;

use super::Block;

mod spine;
use spine::Spines;

/// Predecessors, reachability from the entry and a topological order of the strongly
/// connected components of one CFG, shared by every candidate checked against it.
pub(super) struct Graph {
    incoming: Vec<Vec<usize>>,
    reached: Vec<bool>,
    /// Along every edge the order never decreases, and it is equal only inside one cycle.
    order: Vec<usize>,
    spines: Spines,
    /// Per-block tables a sweep borrows and leaves cleared, so that none allocates its own.
    spare: RefCell<Spare>,
}

#[derive(Default)]
struct Spare {
    /// Whether each block is in the scope being swept.
    member: Vec<bool>,
    /// One more than the position of each block's state among those stored; zero for none.
    slot: Vec<u32>,
    /// A scope's numbers, the stretches it passed over and the blocks it entered them by, and
    /// the stretches a sweep passed over.
    touched: Vec<usize>,
    entered: Vec<(usize, usize)>,
    scoped: Stretches,
    swept: Stretches,
}

impl Graph {
    pub(super) fn new(blocks: &[Block]) -> Self {
        let mut incoming = vec![Vec::new(); blocks.len()];

        for (from, block) in blocks.iter().enumerate() {
            for &to in &block.next {
                incoming[to].push(from);
            }
        }

        let mut reached = vec![false; blocks.len()];

        if !blocks.is_empty() {
            let mut stack = vec![0];

            reached[0] = true;

            while let Some(i) = stack.pop() {
                for &next in &blocks[i].next {
                    if !reached[next] {
                        reached[next] = true;
                        stack.push(next);
                    }
                }
            }
        }

        Self {
            spines: Spines::new(blocks, &incoming),
            incoming,
            reached,
            order: components(blocks),
            spare: RefCell::default(),
        }
    }

    /// Whether `block` is reachable from the entry.
    pub(super) fn reached(&self, block: usize) -> bool {
        self.reached[block]
    }

    /// `blocks` as the numbers [`Spines::land`] searches.
    pub(super) fn numbers(&self, blocks: impl IntoIterator<Item = usize>) -> Vec<usize> {
        let mut numbers = Vec::new();

        self.number_into(&mut numbers, blocks);
        numbers
    }

    fn number_into(&self, numbers: &mut Vec<usize>, blocks: impl IntoIterator<Item = usize>) {
        numbers.clear();
        numbers.extend(blocks.into_iter().map(|b| self.spines.number[b]));
        numbers.sort_unstable();
        numbers.dedup();
    }

    /// [`Graph::numbers`] in the list the last scope returned.
    fn borrow_numbers(&self, blocks: impl IntoIterator<Item = usize>) -> Vec<usize> {
        let mut numbers = std::mem::take(&mut self.spare.borrow_mut().touched);

        self.number_into(&mut numbers, blocks);
        numbers
    }

    /// The blocks reachable from `seed` without passing a block ordered after every one of
    /// `observations`, and those of them that also receive the entry state from outside.
    /// `touched` are the blocks whose operations the candidate depends on; `None` visits all.
    pub(super) fn scope(
        &self,
        blocks: &[Block],
        seed: usize,
        observations: impl IntoIterator<Item = usize>,
        touched: Option<impl Iterator<Item = usize>>,
    ) -> Scope<'_> {
        let last = observations
            .into_iter()
            .map(|b| self.order[b])
            .max()
            .unwrap_or(self.order[seed]);
        let touched = touched.map(|t| self.borrow_numbers(t));
        let mut member = std::mem::take(&mut self.spare.borrow_mut().member);

        member.resize(blocks.len(), false);
        let mut found = Vec::new();
        // The blocks an edge enters that are passed over, with where the sweep lands.
        let (mut entered, mut passed) = {
            let mut spare = self.spare.borrow_mut();

            (
                std::mem::take(&mut spare.entered),
                std::mem::take(&mut spare.scoped),
            )
        };

        if self.order[seed] <= last {
            member[seed] = true;
            found.push(seed);
        }

        let mut at = 0;

        while at < found.len() {
            for &next in &blocks[found[at]].next {
                // A stretch is passed over here even where an operation in it forgets what every
                // cell holds: that changes which blocks are visited, not where the sweep enters.
                let to = self.land(next, touched.as_deref(), &[]);

                if self.order[to] > last {
                    continue;
                }

                if to != next {
                    passed.add(&self.spines, next, to);
                    entered.push((next, to));
                }

                if !std::mem::replace(&mut member[to], true) {
                    found.push(to);
                }
            }

            at += 1;
        }

        // Every predecessor of a block that is passed over is inside the stretch or enters it
        // through its head, so only the heads and the blocks landed on can be entered from
        // outside.
        let outside = |b: usize| {
            self.incoming[b].iter().any(|&p| {
                !member[p] && self.reached[p] && passed.landing(&self.spines, p).is_none()
            })
        };
        let mut starts: Vec<_> = found
            .iter()
            .map(|&b| (b, b))
            .chain(entered.iter().copied())
            .filter(|&(head, _)| head == 0 || outside(head))
            .map(|(head, _)| head)
            .collect();

        starts.sort_unstable();
        starts.dedup();

        for &block in &found {
            member[block] = false;
        }

        entered.clear();
        passed.0.clear();
        let mut spare = self.spare.borrow_mut();

        spare.member = member;
        spare.entered = entered;
        spare.scoped = passed;
        Scope {
            graph: self,
            last,
            touched,
            starts,
        }
    }

    /// Every block reachable from the entry.
    pub(super) fn whole(&self, touched: Option<impl Iterator<Item = usize>>) -> Scope<'_> {
        Scope {
            graph: self,
            last: usize::MAX,
            touched: touched.map(|t| self.borrow_numbers(t)),
            starts: vec![0],
        }
    }

    /// Where a walk entering `block` goes, when only the operations in the blocks numbered
    /// `touched` and `clearing` change what it knows (see [`Graph::numbers`]).
    pub(super) fn land(
        &self,
        block: usize,
        touched: Option<&[usize]>,
        clearing: &[usize],
    ) -> usize {
        touched.map_or(block, |t| self.spines.land(block, t, clearing))
    }
}

/// The blocks a sweep passed over, as ranges of dominator-tree numbers ending where it landed:
/// the end of each range, its start and the block there, in order of the ends.
#[derive(Default)]
struct Stretches(Vec<(usize, usize, usize)>);

impl Stretches {
    /// Records that a sweep entering `from` went straight to `to`.
    fn add(&mut self, spines: &Spines, from: usize, to: usize) {
        let (start, end) = (spines.number[from], spines.number[to]);

        match self.0.binary_search_by_key(&end, |range| range.0) {
            Ok(at) => self.0[at].1 = self.0[at].1.min(start),
            Err(at) => self.0.insert(at, (end, start, to)),
        }
    }

    /// Where the sweep that passed over `block` landed.
    fn landing(&self, spines: &Spines, block: usize) -> Option<usize> {
        let number = spines.number[block];
        let &(_, start, to) = self
            .0
            .get(self.0.partition_point(|range| range.0 <= number))?;

        (start <= number).then_some(to)
    }
}

/// Where a sweep begins and which blocks it may enter.
pub(super) struct Scope<'g> {
    graph: &'g Graph,
    /// The order no block of the sweep is past.
    last: usize,
    /// The numbers of the blocks the sweep cannot pass over, sorted; `None` to visit each.
    touched: Option<Vec<usize>>,
    pub(super) starts: Vec<usize>,
}

impl Scope<'_> {
    /// The block to visit for an edge into `next`, or `None` if the sweep ends there.
    /// `clearing` numbers the blocks that only forget what cells hold, and is empty for a
    /// state whose cells hold nothing.
    pub(super) fn step(
        &self,
        states: &mut States<'_>,
        next: usize,
        clearing: &[usize],
    ) -> Option<usize> {
        let to = self.graph.land(next, self.touched.as_deref(), clearing);

        if self.graph.order[to] > self.last {
            return None;
        }

        if to != next {
            states.passed.add(&self.graph.spines, next, to);
        }

        Some(to)
    }

    /// The states before a sweep, holding `entry` at its starts, and the blocks to visit.
    pub(super) fn begin<'a>(
        &self,
        graph: &'a Graph,
        entry: Vec<u8>,
    ) -> (States<'a>, VecDeque<usize>) {
        let mut states = States::new(graph, entry);
        let mut queue = VecDeque::new();

        // The entry state holds nothing to forget.
        for &start in &self.starts {
            if let Some(at) = self.step(&mut states, start, &[])
                && states.visited(at).is_none()
            {
                states.store_entry(at);
                queue.push_back(at);
            }
        }

        (states, queue)
    }
}

/// The states a sweep computed. A block it passed over holds the state of where it landed, and
/// another it did not visit but the entry reaches holds the entry state, which is what every
/// path that avoids the candidate leaves there.
pub(super) struct States<'a> {
    graph: &'a Graph,
    /// Where each visited block's state is in `data`, in units of one state, plus one.
    slot: Vec<u32>,
    /// The visited blocks, in the order their states were first stored.
    visited: Vec<usize>,
    /// The states of the visited blocks, one after another.
    data: Vec<u8>,
    entry: Vec<u8>,
    passed: Stretches,
}

impl<'a> States<'a> {
    pub(super) fn new(graph: &'a Graph, entry: Vec<u8>) -> Self {
        let mut slot = std::mem::take(&mut graph.spare.borrow_mut().slot);

        slot.resize(graph.reached.len(), 0);
        Self {
            graph,
            slot,
            visited: Vec::new(),
            data: Vec::new(),
            entry,
            passed: std::mem::take(&mut graph.spare.borrow_mut().swept),
        }
    }

    fn at(&self, slot: u32) -> &[u8] {
        let width = self.entry.len();
        let start = (slot - 1) as usize * width;

        &self.data[start..start + width]
    }

    /// The blocks with an edge into `block`.
    pub(super) fn predecessors(&self, block: usize) -> &[usize] {
        &self.graph.incoming[block]
    }

    pub(super) fn get(&self, block: usize) -> Option<&[u8]> {
        self.visited(block)
            .or_else(|| {
                let at = self.passed.landing(&self.graph.spines, block)?;

                self.visited(at)
            })
            .or_else(|| self.graph.reached(block).then_some(&self.entry[..]))
    }

    pub(super) fn visited(&self, block: usize) -> Option<&[u8]> {
        match self.slot[block] {
            0 => None,
            slot => Some(self.at(slot)),
        }
    }

    /// Stores the entry state at `block`, which holds no state yet.
    fn store_entry(&mut self, block: usize) {
        debug_assert_eq!(self.slot[block], 0);
        self.visited.push(block);
        self.slot[block] = self.visited.len() as u32;
        self.data.extend_from_slice(&self.entry);
    }

    /// Joins `incoming` into the state at `block`; whether that changed it.
    pub(super) fn join(&mut self, block: usize, incoming: &[u8]) -> bool {
        let width = self.entry.len();

        debug_assert_eq!(incoming.len(), width);

        if self.slot[block] == 0 {
            self.visited.push(block);
            self.slot[block] = self.visited.len() as u32;
            self.data.extend_from_slice(incoming);

            return true;
        }

        let start = (self.slot[block] - 1) as usize * width;
        let mut changed = false;

        for (old, &new) in self.data[start..start + width].iter_mut().zip(incoming) {
            let joined = *old | new;

            changed |= joined != *old;
            *old = joined;
        }

        changed
    }

    /// The blocks a sweep visited, in order.
    pub(super) fn swept(&self) -> Vec<usize> {
        let mut blocks = self.visited.clone();

        blocks.sort_unstable();
        blocks
    }
}

impl Drop for States<'_> {
    fn drop(&mut self) {
        for &block in &self.visited {
            self.slot[block] = 0;
        }

        self.passed.0.clear();
        let mut spare = self.graph.spare.borrow_mut();

        spare.slot = std::mem::take(&mut self.slot);
        spare.swept = std::mem::take(&mut self.passed);
    }
}

/// Topological order of the strongly connected components (iterative Tarjan).
fn components(blocks: &[Block]) -> Vec<usize> {
    const NONE: usize = usize::MAX;
    let n = blocks.len();
    let mut index = vec![NONE; n];
    let mut low = vec![0; n];
    let mut on_stack = vec![false; n];
    let mut stack = Vec::new();
    let mut component = vec![NONE; n];
    let mut count = 0;
    let mut counter = 0;

    for root in 0..n {
        if index[root] != NONE {
            continue;
        }

        let mut work = vec![(root, 0usize)];

        index[root] = counter;
        low[root] = counter;
        counter += 1;
        stack.push(root);
        on_stack[root] = true;

        while let Some(&(node, edge)) = work.last() {
            if let Some(&next) = blocks[node].next.get(edge) {
                work.last_mut().unwrap().1 += 1;

                if index[next] == NONE {
                    index[next] = counter;
                    low[next] = counter;
                    counter += 1;
                    stack.push(next);
                    on_stack[next] = true;
                    work.push((next, 0));
                } else if on_stack[next] {
                    low[node] = low[node].min(index[next]);
                }
            } else {
                work.pop();

                if let Some(&(parent, _)) = work.last() {
                    low[parent] = low[parent].min(low[node]);
                }

                if low[node] == index[node] {
                    loop {
                        let member = stack.pop().unwrap();

                        on_stack[member] = false;
                        component[member] = count;

                        if member == node {
                            break;
                        }
                    }

                    count += 1;
                }
            }
        }
    }

    // Tarjan finishes a component after everything it reaches.
    component.iter().map(|&c| count - 1 - c).collect()
}
