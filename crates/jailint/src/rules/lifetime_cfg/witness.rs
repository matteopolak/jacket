//! Why a value is dead, or let out, where a finding reports it: one walk back from there, over
//! blocks and the cells that held the value. The first start it meets ends a shortest bad path;
//! the graph it leaves counts the others.
use std::hash::Hash;

use super::region::States;
use super::sweep::{Before, DEAD, DISPLACED, LIVE, Sweep};
use super::tasks::{Op as Task, Token};
use super::{Built, Cx, Finding, HashMap, Op, Span};

/// The nodes met going back from the first one, each once.
struct Walk<N> {
    nodes: Vec<N>,
    /// The nodes before each, and for a shortest way the one after it.
    edges: Vec<Vec<usize>>,
    next: Vec<Option<usize>>,
    /// The nodes that are starts, nearest first.
    starts: Vec<usize>,
}

impl<N: Copy + Eq + Hash> Walk<N> {
    /// `before` lists the nodes before one, or says that it is a start.
    fn back(from: N, mut before: impl FnMut(N, &mut Vec<N>) -> bool) -> Self {
        let mut ids = HashMap::from_iter([(from, 0)]);
        let mut out = Self {
            nodes: vec![from],
            edges: Vec::new(),
            next: vec![None],
            starts: Vec::new(),
        };
        let mut found = Vec::new();

        // Breadth first, so the way to each node is a shortest one.
        while let Some(&node) = out.nodes.get(out.edges.len()) {
            let id = out.edges.len();

            if before(node, &mut found) {
                out.starts.push(id);
            }

            out.edges.push(
                found
                    .drain(..)
                    .map(|node| {
                        *ids.entry(node).or_insert_with(|| {
                            out.nodes.push(node);
                            out.next.push(Some(id));
                            out.nodes.len() - 1
                        })
                    })
                    .collect(),
            );
        }

        out
    }

    /// The conditions on a shortest way from a start, and how many other ways there are.
    fn path(&self, built: &Built, block: impl Fn(N) -> usize) -> Option<Path> {
        let start = *self.starts.first()?;
        let mut decisions = Vec::new();

        for (id, next) in std::iter::successors(Some(start), |&id| self.next[id])
            .filter_map(|id| Some((id, self.next[id]?)))
        {
            if let Op::Decision(span, yes, no, ..) = built.blocks[block(self.nodes[id])].op {
                let next = block(self.nodes[next]);

                if (next == yes || next == no) && !decisions.contains(&(span, next == yes)) {
                    decisions.push((span, next == yes));
                }
            }
        }

        Some(Path {
            start: block(self.nodes[start]),
            decisions,
            others: self.others(),
        })
    }

    /// How many ways there are besides one. A cycle that a way passes makes infinitely many.
    fn others(&self) -> String {
        let mut after = vec![Vec::new(); self.edges.len()];

        for (id, before) in self.edges.iter().enumerate() {
            for &b in before {
                after[b].push(id);
            }
        }

        let mut useful = vec![false; self.edges.len()];
        let mut queue = self.starts.clone();

        while let Some(id) = queue.pop() {
            if !std::mem::replace(&mut useful[id], true) {
                queue.extend(&after[id]);
            }
        }

        // The ways from each node to the first, once those of every node after it are known.
        let mut waiting: Vec<_> = after.iter().map(Vec::len).collect();
        let mut ways = vec![0u64; self.edges.len()];
        let mut visited = 0;

        for (id, after) in after.iter().enumerate() {
            waiting[id] = after.iter().filter(|&&a| useful[a]).count();
        }

        ways[0] = 1;
        queue.extend((0..useful.len()).filter(|&id| useful[id] && waiting[id] == 0));

        while let Some(id) = queue.pop() {
            visited += 1;

            for &before in self.edges[id].iter().filter(|&&b| useful[b]) {
                ways[before] = ways[before].saturating_add(ways[id]);
                waiting[before] -= 1;

                if waiting[before] == 0 {
                    queue.push(before);
                }
            }
        }

        if visited != useful.iter().filter(|&&u| u).count() {
            return "infinitely many additional bad walks through a loop".into();
        }

        let others = (self.starts.iter())
            .fold(0u64, |sum, &id| sum.saturating_add(ways[id]))
            .saturating_sub(1);

        format!(
            "{others} other bad path{}",
            if others == 1 {
                ""
            } else {
                "s"
            }
        )
    }
}

/// A shortest bad path.
pub(super) struct Path {
    /// The block it starts at.
    pub(super) start: usize,
    /// The conditions it takes, in order.
    pub(super) decisions: Vec<(Span, bool)>,
    /// How many other bad paths there are, in words.
    pub(super) others: String,
}

/// What a cell held when a block was entered.
#[derive(Clone, Copy, Hash, PartialEq, Eq)]
enum Life {
    /// Nothing yet: the candidate starts in the block.
    Unborn,
    Alive,
    Dead,
}

type Node = (usize, usize, Life);

/// Why a finding is one.
pub(super) struct Why {
    /// The block and the cell of the value it is about, and whether that is dead there.
    node: Node,
    /// The blocks that end its life, one for each place they are written, in order.
    pub(super) ends: Vec<(usize, Span)>,
}

impl Why {
    /// Why the cell at `at` holds a value at `block` that is dead, or `alive` where only that
    /// it gets there matters.
    pub(super) fn new(
        sweep: &Sweep<'_>,
        states: &States<'_>,
        (block, at): (usize, usize),
        alive: bool,
    ) -> Self {
        let life = if alive {
            Life::Alive
        } else {
            Life::Dead
        };
        let node = (block, at, life);
        let mut ends = Vec::new();

        Walk::back(node, |node, found| {
            if node.2 == Life::Dead {
                for (p, at, life) in earlier(sweep, states, node) {
                    match &sweep.built.blocks[p].op {
                        Op::End(end) if life == Life::Alive => ends.push((p, end.span)),
                        _ => found.push((p, at, life)),
                    }
                }
            }

            false
        });

        ends.sort_by_key(|&(block, s)| (s.file.0, s.start, s.end, block));
        ends.dedup_by_key(|&mut (_, s)| s);

        Self {
            node,
            ends,
        }
    }

    /// Adds how the value gets there, in strict mode, and the procedures an indirect call that
    /// ends it can reach.
    pub(super) fn describe(&self, sweep: &Sweep<'_>, states: &States<'_>, report: &mut Finding) {
        let walk = || {
            Walk::back(self.node, |node, found| {
                found.extend(earlier(sweep, states, node));
                node.2 == Life::Unborn
            })
        };

        if sweep.cx.lifetime_mode == jacket_config::LifetimeMode::Strict
            && let Some(path) = walk().path(sweep.built, |(block, ..)| block)
        {
            report
                .message
                .push_str(&format!("; shortest bad path shown ({})", path.others));

            for (span, taken) in path.decisions {
                report.secondary.push((
                    span,
                    format!("shortest bad path takes this condition as {taken}"),
                ));
            }
        }

        targets(sweep.cx, sweep.built, &self.ends, report);
    }
}

/// What the cells held that gave a node its value, at the blocks before it.
fn earlier(
    sweep: &Sweep<'_>,
    states: &States<'_>,
    (block, at, life): Node,
) -> impl Iterator<Item = Node> {
    let before = if life == Life::Unborn {
        &[]
    } else {
        states.predecessors(block)
    };

    before.iter().flat_map(move |&p| {
        let mut out = [None, None];
        let Some(state) = states.get(p) else {
            return out.into_iter().flatten();
        };
        let (at, seed) = match sweep.before(p, at, life == Life::Alive) {
            Before::Cell(at) => (at, false),
            Before::Start(from) if from.is_some() || life == Life::Alive => {
                (from.unwrap_or(at), true)
            }
            _ => return out.into_iter().flatten(),
        };
        let end = match &sweep.built.blocks[p].op {
            Op::End(end) if sweep.ends(end, state) == Some(DEAD) => Some(end),
            _ => None,
        };

        if life == Life::Alive {
            let kept = match end {
                Some(end) if end.sure => !sweep.living(end),
                _ => LIVE | DISPLACED,
            };

            if seed {
                out[0] = Some((p, at, Life::Unborn));
            } else if state[at] & (LIVE | DISPLACED) & kept != 0 {
                out[0] = Some((p, at, Life::Alive));
            }
        } else {
            if end.is_some_and(|end| state[at] & sweep.living(end) != 0) {
                out[0] = Some((p, at, Life::Alive));
            }

            if state[at] & DEAD != 0 {
                out[1] = Some((p, at, Life::Dead));
            }
        }

        out.into_iter().flatten()
    })
}

/// How the borrower of `token` that is still at work at `block` was started, without passing
/// its completion.
pub(super) fn borrowed(
    built: &Built,
    states: &States<'_>,
    block: usize,
    token: Token,
) -> Option<Path> {
    let blocks = &built.blocks;

    Walk::back((block, false), |(block, start), found| {
        if start {
            return true;
        }

        for &p in states.predecessors(block) {
            let completed = match blocks[p].op {
                Op::Task(Task::End(t)) => t == token,
                Op::Decision(_, yes, _, Some(t), _) => t == token && block == yes,
                _ => false,
            };

            if !completed && states.get(p).is_some() {
                let starts =
                    matches!(blocks[p].op, Op::Task(Task::Start { token: t, .. }) if t == token);

                found.push((p, starts));
            }
        }

        false
    })
    .path(built, |(block, _)| block)
}

/// Names the procedures an indirect call at one of `ends` can reach.
fn targets(cx: &Cx, built: &Built, ends: &[(usize, Span)], report: &mut Finding) {
    let mut unknown = false;

    for block in &built.blocks {
        let Op::Indirect(set, span) = &block.op else {
            continue;
        };

        if !ends.iter().any(|(_, end)| end == span) {
            continue;
        }

        let ids = set.ordered();
        let names = ids
            .iter()
            .take(7)
            .map(|p| cx.compiler.pr.procs[p.0 as usize].name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let site = cx.compiler.src.sources.snippet(*span);
        let callee = site.split('(').next().unwrap_or("the procedure value");

        if cx.lifetime_mode == jacket_config::LifetimeMode::Must {
            report.message.push_str(&format!(
                "; all {} targets of `{callee}` invalidate this storage: {names}",
                ids.len()
            ));
        } else if !set.unknown {
            report.message.push_str(&format!("; possible targets of `{callee}`: {names}; the labelled chain identifies an invalidating target"));
        } else if !std::mem::replace(&mut unknown, true) {
            report.message.push_str("; this procedure value includes Unknown (strict mode assumes argument-reachable invalidation)");
        }

        if ids.len() > 7 {
            report
                .message
                .push_str(&format!(" ({} more targets)", ids.len() - 7));
        }

        for id in ids.into_iter().take(7) {
            report.secondary.push((
                cx.compiler.pr.procs[id.0 as usize].span,
                "possible procedure target".into(),
            ));
        }
    }
}
