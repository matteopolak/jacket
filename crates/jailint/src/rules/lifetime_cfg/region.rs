//! The blocks one candidate's dataflow has to visit.
//!
//! A candidate only changes state after it is seeded, and only matters up to the last block
//! that observes one of its cells. Every other block carries the entry state unchanged, so a
//! sweep over the whole CFG for each candidate costs quadratic time in the body's size.
use std::cell::RefCell;
use std::collections::VecDeque;

use super::Block;

/// Predecessors, reachability from the entry and a topological order of the strongly
/// connected components of one CFG, shared by every candidate checked against it.
pub(super) struct Graph {
    incoming: Vec<Vec<usize>>,
    reached: Vec<bool>,
    /// Along every edge the order never decreases, and it is equal only inside one cycle.
    order: Vec<usize>,
    /// Per-block tables a sweep borrows and leaves cleared, so that none allocates its own.
    spare: RefCell<Spare>,
}

#[derive(Default)]
struct Spare {
    /// Whether each block is in the scope being swept.
    member: Vec<bool>,
    /// One more than the position of each block's state among those stored; zero for none.
    slot: Vec<u32>,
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

    /// The blocks reachable from `seed` without passing a block ordered after every one of
    /// `observations`, and those of them that also receive the entry state from outside.
    pub(super) fn scope(
        &self,
        blocks: &[Block],
        seed: usize,
        observations: impl IntoIterator<Item = usize>,
    ) -> Scope<'_> {
        let last = observations
            .into_iter()
            .map(|b| self.order[b])
            .max()
            .unwrap_or(self.order[seed]);
        let mut member = std::mem::take(&mut self.spare.borrow_mut().member);

        member.resize(blocks.len(), false);
        let mut found = Vec::new();

        if self.order[seed] <= last {
            member[seed] = true;
            found.push(seed);
        }

        let mut at = 0;

        while at < found.len() {
            for &next in &blocks[found[at]].next {
                if self.order[next] <= last && !std::mem::replace(&mut member[next], true) {
                    found.push(next);
                }
            }

            at += 1;
        }

        let mut starts: Vec<_> = found
            .iter()
            .copied()
            .filter(|&b| {
                b == 0
                    || self.incoming[b]
                        .iter()
                        .any(|&p| !member[p] && self.reached[p])
            })
            .collect();

        starts.sort_unstable();
        Scope {
            graph: Some(self),
            member,
            found,
            starts,
        }
    }
}

/// Where a sweep begins and which blocks it may enter.
pub(super) struct Scope<'g> {
    /// The graph whose table `member` was borrowed from; `None` admits every block.
    graph: Option<&'g Graph>,
    member: Vec<bool>,
    /// The blocks marked in `member`.
    found: Vec<usize>,
    pub(super) starts: Vec<usize>,
}

impl Scope<'_> {
    /// Every block reachable from the entry.
    pub(super) fn whole() -> Self {
        Self {
            graph: None,
            member: Vec::new(),
            found: Vec::new(),
            starts: vec![0],
        }
    }

    pub(super) fn contains(&self, block: usize) -> bool {
        self.graph.is_none() || self.member[block]
    }

    /// The states before a sweep, holding `entry` at its starts, and the starts to visit.
    pub(super) fn begin<'a>(
        &self,
        graph: &'a Graph,
        entry: Vec<u8>,
    ) -> (States<'a>, VecDeque<usize>) {
        let mut states = States::new(graph, entry);

        for &start in &self.starts {
            states.store_entry(start);
        }

        (states, self.starts.iter().copied().collect())
    }
}

impl Drop for Scope<'_> {
    fn drop(&mut self) {
        if let Some(graph) = self.graph {
            for &block in &self.found {
                self.member[block] = false;
            }

            graph.spare.borrow_mut().member = std::mem::take(&mut self.member);
        }
    }
}

/// The states a sweep computed. A block it did not visit but the entry reaches holds the
/// entry state, which is what every path that avoids the candidate leaves there.
pub(super) struct States<'a> {
    graph: &'a Graph,
    /// Where each visited block's state is in `data`, in units of one state, plus one.
    slot: Vec<u32>,
    /// The visited blocks, in the order their states were first stored.
    visited: Vec<usize>,
    /// The states of the visited blocks, one after another.
    data: Vec<u8>,
    entry: Vec<u8>,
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

        self.graph.spare.borrow_mut().slot = std::mem::take(&mut self.slot);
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
