//! The order a function's blocks are written in. Passes over the IR append the blocks they
//! make (the stack trace's push goes behind the whole body), so written by number the code of
//! a statement can come after the loops that follow it: more jumps, and a line table whose
//! first row past the prologue is not the first statement's. The lowering writes them in the
//! order they run instead (their numbers stay): each loop's blocks together, what leaves it
//! after its last one, nested loops likewise; a branch's `then` block before its `else` block.

use jaic::ir::{Func, Term};

/// The order of one function's blocks, with the memory finding it takes, kept between
/// functions.
#[derive(Default)]
pub(crate) struct Layout {
    /// The blocks in the order to write them: those reached from block 0 first, the rest
    /// by number.
    pub(crate) order: Vec<u32>,
    /// The innermost region each block has been put in. A walk follows only edges that stay
    /// in its own region, so the edges back to a loop's header are not followed inside it.
    region: Vec<u32>,
    /// When the present walk found each block (0: not yet, `u32::MAX`: its component is out),
    /// and the earliest block it leads back to.
    found: Vec<u32>,
    low: Vec<u32>,
    clock: u32,
    regions: u32,
    /// The blocks whose component is not yet known.
    open: Vec<u32>,
    /// A block and how many of its successors are left to visit, the last one first.
    stack: Vec<(u32, u32)>,
    /// The components of the walks in progress, one after another, and where each ends.
    components: Vec<u32>,
    ends: Vec<usize>,
}

/// The blocks a block goes to.
trait Graph {
    fn successors(&self, block: u32) -> u32;
    fn successor(&self, block: u32, i: u32) -> u32;
}

impl Graph for Func {
    fn successors(&self, block: u32) -> u32 {
        match &self.blocks[block as usize].term {
            Term::Jump(_) => 1,
            Term::Branch {
                ..
            } => 2,
            Term::Switch {
                cases, ..
            } => cases.len() as u32 + 1,
            Term::Ret(_) | Term::Unreachable => 0,
        }
    }

    fn successor(&self, block: u32, i: u32) -> u32 {
        let term = &self.blocks[block as usize].term;

        term.successor(i as usize).expect("a successor in range").0
    }
}

impl Layout {
    /// Fills `order` for `func`.
    pub(crate) fn run(&mut self, func: &Func) {
        self.run_graph(func.blocks.len(), func);
    }

    fn run_graph(&mut self, count: usize, graph: &(impl Graph + ?Sized)) {
        self.order.clear();
        self.region.clear();
        self.region.resize(count, 0);
        self.found.clear();
        self.found.resize(count, 0);
        self.low.clear();
        self.low.resize(count, 0);
        self.clock = 0;
        self.regions = 0;

        if count == 0 {
            return;
        }

        self.region_in_order(graph, 0, None);

        // `found` of every block reached is not 0.
        let found = &self.found;

        self.order
            .extend((0..count as u32).filter(|&b| found[b as usize] == 0));
    }

    /// Tarjan's strongly connected components, run again inside each loop without its header:
    /// appends the blocks of region `region` reached from `header`'s successors (without a
    /// header, from block 0).
    fn region_in_order(&mut self, graph: &(impl Graph + ?Sized), region: u32, header: Option<u32>) {
        let (first_block, first_end) = (self.components.len(), self.ends.len());
        let mut roots = header.map_or(1, |h| graph.successors(h));

        // Components come out last first, so the last root is walked first.
        while roots > 0 {
            roots -= 1;
            let root = header.map_or(0, |h| graph.successor(h, roots));

            if self.region[root as usize] == region && self.found[root as usize] == 0 {
                self.walk(graph, region, root);
            }
        }

        let mut end = self.ends.len();

        while end > first_end {
            end -= 1;
            let start = if end == first_end {
                first_block
            } else {
                self.ends[end - 1]
            };
            let stop = self.ends[end];
            // The first block the walk found is where the loop is entered.
            let entered = self.components[start];

            self.order.push(entered);

            if stop - start == 1 {
                continue;
            }

            self.regions += 1;
            let inner = self.regions;

            for &b in &self.components[start + 1..stop] {
                self.region[b as usize] = inner;
                self.found[b as usize] = 0;
            }

            self.region_in_order(graph, inner, Some(entered));
        }

        self.components.truncate(first_block);
        self.ends.truncate(first_end);
    }

    fn walk(&mut self, graph: &(impl Graph + ?Sized), region: u32, root: u32) {
        self.enter(graph, root);

        while let Some(&mut (block, ref mut left)) = self.stack.last_mut() {
            if *left > 0 {
                *left -= 1;
                let next = graph.successor(block, *left);

                if self.region[next as usize] != region {
                    continue;
                }

                if self.found[next as usize] == 0 {
                    self.enter(graph, next);
                } else {
                    let found = self.found[next as usize];

                    self.low[block as usize] = self.low[block as usize].min(found);
                }

                continue;
            }

            self.stack.pop();

            if let Some(&(parent, _)) = self.stack.last() {
                self.low[parent as usize] = self.low[parent as usize].min(self.low[block as usize]);
            }

            if self.low[block as usize] == self.found[block as usize] {
                let at = self
                    .open
                    .iter()
                    .rposition(|&b| b == block)
                    .expect("still open");

                for &b in &self.open[at..] {
                    self.found[b as usize] = u32::MAX;
                }

                self.components.extend(self.open.drain(at..));
                self.ends.push(self.components.len());
            }
        }
    }

    fn enter(&mut self, graph: &(impl Graph + ?Sized), block: u32) {
        self.clock += 1;
        self.found[block as usize] = self.clock;
        self.low[block as usize] = self.clock;
        self.open.push(block);
        self.stack.push((block, graph.successors(block)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Graph for [&[u32]] {
        fn successors(&self, block: u32) -> u32 {
            self[block as usize].len() as u32
        }

        fn successor(&self, block: u32, i: u32) -> u32 {
            self[block as usize][i as usize]
        }
    }

    /// The order of a graph whose block `i` goes to `next[i]`.
    fn ordered(next: &[&[u32]]) -> Vec<u32> {
        let mut layout = Layout::default();

        layout.run_graph(next.len(), next);
        layout.order
    }

    #[test]
    fn a_loop_left_by_its_then_branch_stays_together() {
        // 0 -> header 1; 1: break (2) or body (3); the body goes back; 2 then returns (4).
        assert_eq!(ordered(&[&[1], &[2, 3], &[4], &[1], &[]]), [0, 1, 3, 2, 4]);
    }

    #[test]
    fn both_exits_of_a_loop_follow_it() {
        // Header 1: exit 4 or body 2; 2: exit 5 or 3; 3 goes back.
        let next: &[&[u32]] = &[&[1], &[4, 2], &[5, 3], &[1], &[5], &[]];

        assert_eq!(ordered(next), [0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn a_nested_loop_stays_together_when_a_break_leaves_both() {
        // Outer header 1: body 2 or out (6). Inner header 2: body 3 or out (5). 3: break the
        // outer loop (6) or continue the inner one (4 -> 2). 5 goes back to the outer header.
        let next: &[&[u32]] = &[&[1], &[2, 6], &[3, 5], &[6, 4], &[2], &[1], &[]];

        assert_eq!(ordered(next), [0, 1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn a_switch_in_a_loop_keeps_its_cases_inside() {
        // Header 1: exit 6 or the switch 2 over cases 3 and 4, default 5; all go back.
        let next: &[&[u32]] = &[&[1], &[6, 2], &[3, 4, 5], &[1], &[1], &[1], &[]];

        assert_eq!(ordered(next), [0, 1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn appended_entry_blocks_go_where_they_run_and_unreachable_ones_last() {
        // 0 -> 4 -> 1, a loop 1-2, then 3; 5 is reached by nothing.
        let next: &[&[u32]] = &[&[4], &[2, 3], &[1], &[], &[1], &[3]];

        assert_eq!(ordered(next), [0, 4, 1, 2, 3, 5]);
    }
}
