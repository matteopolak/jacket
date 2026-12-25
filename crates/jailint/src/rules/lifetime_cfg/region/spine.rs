//! Stretches of a CFG a sweep can pass over in one step.
//!
//! Where a block `s` dominates a block `t`, `t` postdominates `s`, and no edge leaves what lies
//! between them, a candidate that no operation there touches reaches `t` in the state it had at
//! `s`. Such links chain into spines, and the dominator tree is numbered with the next block of a
//! spine last, so what lies between two blocks of one spine is a range of numbers.
use super::Block;

const NONE: usize = usize::MAX;

/// The spines of one CFG.
pub(super) struct Spines {
    /// Each block's number in the dominator tree; `NONE` for one the entry does not reach.
    pub(super) number: Vec<usize>,
    /// Where each block is in `chains`, and where its spine ends there.
    place: Vec<(usize, usize)>,
    /// The blocks of every spine, one spine after another.
    chains: Vec<usize>,
}

impl Spines {
    pub(super) fn new(blocks: &[Block], incoming: &[Vec<usize>]) -> Self {
        let n = blocks.len();
        let next: Vec<&[usize]> = blocks.iter().map(|b| b.next.as_slice()).collect();
        // The dominator tree of the CFG, and of its reverse from one exit (block `n`) that
        // every block without a successor leads to.
        let dominator = dominators(n, 0, |b| next[b], |b| &incoming[b]);
        let exits: Vec<usize> = (0..n).filter(|&b| next[b].is_empty()).collect();
        let end = [n];
        let postdominator = dominators(
            n + 1,
            n,
            |b| {
                if b == n {
                    &exits
                } else {
                    &incoming[b]
                }
            },
            |b| {
                if b == n {
                    &[]
                } else if next[b].is_empty() {
                    &end
                } else {
                    next[b]
                }
            },
        );
        let mut link: Vec<usize> = (0..n)
            .map(|s| {
                let t = postdominator[s];

                if t < n && t != s && dominator[t] == s {
                    t
                } else {
                    NONE
                }
            })
            .collect();
        let (number, order) = preorder(&dominator, &link);

        // Cut the links an edge leaves in the middle of.
        let reach = Ranges::new(order.iter().map(|&b| {
            next[b].iter().fold((NONE, 0), |(low, high), &to| {
                (low.min(number[to]), high.max(number[to]))
            })
        }));

        for &s in &order {
            let t = link[s];

            if t == NONE {
                continue;
            }

            let (low, high) = reach.of(number[s], number[t]);

            if low < number[s] || high > number[t] {
                link[s] = NONE;
            }
        }

        let mut place = vec![(NONE, 0); n];
        let mut chains = Vec::with_capacity(order.len());

        // A block is numbered before the next one of its spine, so a spine starts at its head.
        for &head in &order {
            if place[head].0 != NONE {
                continue;
            }

            let from = chains.len();
            let mut at = head;

            while at != NONE {
                chains.push(at);
                at = link[at];
            }

            let to = chains.len();

            for (i, &b) in chains[from..].iter().enumerate() {
                place[b] = (from + i, to);
            }
        }

        Self {
            number,
            place,
            chains,
        }
    }

    /// The first block a sweep entering `block` has to visit, when the operations that matter
    /// are in the blocks numbered `touched` or `clearing` (both sorted): the last block of its
    /// spine that is not past the first of them.
    pub(super) fn land(&self, block: usize, touched: &[usize], clearing: &[usize]) -> usize {
        let from = self.number[block];

        if from == NONE {
            return block;
        }

        let first_of = |numbers: &[usize]| {
            numbers
                .get(numbers.partition_point(|&t| t < from))
                .copied()
                .unwrap_or(NONE)
        };
        let first = first_of(touched).min(first_of(clearing));
        let (at, end) = self.place[block];
        let ahead = &self.chains[at..end];
        let passed = ahead.partition_point(|&b| self.number[b] <= first);

        ahead[passed - 1]
    }
}

/// The immediate dominator of every node reachable from `root` (Lengauer and Tarjan, with path
/// compression); `NONE` for `root` and for the others.
fn dominators<'a>(
    n: usize,
    root: usize,
    successors: impl Fn(usize) -> &'a [usize],
    predecessors: impl Fn(usize) -> &'a [usize],
) -> Vec<usize> {
    let mut result = vec![NONE; n];

    if root >= n || n == 0 {
        return result;
    }

    // Depth-first numbering; everything below is in these numbers.
    let mut number = vec![NONE; n];
    let mut node = vec![root];
    let mut parent = vec![0];
    let mut work = vec![(root, 0)];

    number[root] = 0;

    while let Some(&(at, edge)) = work.last() {
        if let Some(&to) = successors(at).get(edge) {
            work.last_mut().unwrap().1 += 1;

            if number[to] == NONE {
                number[to] = node.len();
                node.push(to);
                parent.push(number[at]);
                work.push((to, 0));
            }
        } else {
            work.pop();
        }
    }

    let count = node.len();
    let mut semi: Vec<usize> = (0..count).collect();
    let mut idom = vec![0; count];
    let mut forest = Forest {
        ancestor: vec![NONE; count],
        best: (0..count).collect(),
        path: Vec::new(),
    };
    // The nodes each node semidominates, as linked lists.
    let mut bucket = vec![NONE; count];
    let mut link = vec![NONE; count];

    for w in (1..count).rev() {
        for &from in predecessors(node[w]) {
            if number[from] != NONE {
                let u = forest.eval(number[from], &semi);

                semi[w] = semi[w].min(semi[u]);
            }
        }

        link[w] = bucket[semi[w]];
        bucket[semi[w]] = w;
        forest.ancestor[w] = parent[w];

        let mut v = std::mem::replace(&mut bucket[parent[w]], NONE);

        while v != NONE {
            let u = forest.eval(v, &semi);

            idom[v] = if semi[u] < semi[v] {
                u
            } else {
                parent[w]
            };
            v = link[v];
        }
    }

    for w in 1..count {
        if idom[w] != semi[w] {
            idom[w] = idom[idom[w]];
        }

        result[node[w]] = node[idom[w]];
    }

    result
}

struct Forest {
    ancestor: Vec<usize>,
    /// The node with the least semidominator between each node and its ancestor.
    best: Vec<usize>,
    path: Vec<usize>,
}

impl Forest {
    fn eval(&mut self, v: usize, semi: &[usize]) -> usize {
        if self.ancestor[v] == NONE {
            return v;
        }

        let mut at = v;

        while self.ancestor[self.ancestor[at]] != NONE {
            self.path.push(at);
            at = self.ancestor[at];
        }

        while let Some(x) = self.path.pop() {
            let up = self.ancestor[x];

            if semi[self.best[up]] < semi[self.best[x]] {
                self.best[x] = self.best[up];
            }

            self.ancestor[x] = self.ancestor[up];
        }

        self.best[v]
    }
}

/// Each block's number in a preorder of the dominator tree that visits `link[b]` last among the
/// children of `b`, and the blocks in that order.
fn preorder(dominator: &[usize], link: &[usize]) -> (Vec<usize>, Vec<usize>) {
    let n = dominator.len();
    // The children of each block, as linked lists in block order.
    let mut child = vec![NONE; n];
    let mut sibling = vec![NONE; n];

    for b in (0..n).rev() {
        let above = dominator[b];

        if above != NONE && link[above] != b {
            sibling[b] = child[above];
            child[above] = b;
        }
    }

    let mut number = vec![NONE; n];
    let mut order = Vec::with_capacity(n);
    let mut work = Vec::with_capacity(n);
    let mut found = Vec::new();

    work.extend((n > 0).then_some(0));

    while let Some(b) = work.pop() {
        number[b] = order.len();
        order.push(b);

        // Pushed first, so popped after its siblings' whole subtrees.
        if link[b] != NONE {
            work.push(link[b]);
        }

        let mut c = child[b];

        while c != NONE {
            found.push(c);
            c = sibling[c];
        }

        while let Some(c) = found.pop() {
            work.push(c);
        }
    }

    (number, order)
}

/// The least and greatest of a list of pairs over any range of it.
struct Ranges {
    /// `levels[k][i]` covers `2^k` entries from `i`.
    levels: Vec<Vec<(usize, usize)>>,
}

impl Ranges {
    fn new(values: impl Iterator<Item = (usize, usize)>) -> Self {
        let mut levels = vec![values.collect::<Vec<_>>()];
        let mut half = 1;

        while half * 2 <= levels[0].len() {
            let below = &levels[levels.len() - 1];
            let next = (0..=levels[0].len() - half * 2)
                .map(|i| join(below[i], below[i + half]))
                .collect();

            levels.push(next);
            half *= 2;
        }

        Self {
            levels,
        }
    }

    /// Over the entries `from..to`, which is not empty.
    fn of(&self, from: usize, to: usize) -> (usize, usize) {
        let k = (to - from).ilog2() as usize;

        join(self.levels[k][from], self.levels[k][to - (1 << k)])
    }
}

fn join(a: (usize, usize), b: (usize, usize)) -> (usize, usize) {
    (a.0.min(b.0), a.1.max(b.1))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The immediate dominators by definition: the last node every path goes through.
    fn by_definition(next: &[Vec<usize>]) -> Vec<usize> {
        let n = next.len();
        let reach = |without: usize| {
            let mut seen = vec![false; n];
            let mut work = vec![0];

            while let Some(b) = work.pop() {
                if b != without && !std::mem::replace(&mut seen[b], true) {
                    work.extend(&next[b]);
                }
            }

            seen
        };
        let all = reach(NONE);
        let without: Vec<_> = (0..n).map(reach).collect();
        // Whether every path to `b` goes through `a`.
        let dominates = |a: usize, b: usize| a != b && all[b] && !without[a][b];

        (0..n)
            .map(|b| {
                (0..n)
                    .filter(|&a| dominates(a, b))
                    .find(|&a| (0..n).all(|c| !dominates(c, b) || c == a || dominates(c, a)))
                    .unwrap_or(NONE)
            })
            .collect()
    }

    #[test]
    fn dominators_match_their_definition_on_random_graphs() {
        let mut seed = 1u64;
        let mut random = |below: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) as usize % below
        };

        for _ in 0..2000 {
            let n = 1 + random(9);
            let next: Vec<Vec<usize>> = (0..n)
                .map(|_| (0..random(3)).map(|_| random(n)).collect())
                .collect();
            let mut incoming = vec![Vec::new(); n];

            for (from, successors) in next.iter().enumerate() {
                for &to in successors {
                    incoming[to].push(from);
                }
            }

            let found = dominators(n, 0, |b| &next[b], |b| &incoming[b]);

            assert_eq!(found, by_definition(&next), "{next:?}");
        }
    }
}
