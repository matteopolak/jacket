//! Control-flow fixed points and witness cuts for summaries.
use super::{Effect, Event, HashMap, HashSet, LifetimeBody, MAX_CHAIN, ProcId, Procs};

/// The blocks that are reachable from the entry and from which a normal return is reachable.
pub(super) struct Live(Vec<bool>);

impl Live {
    pub(super) fn contains(&self, block: usize) -> bool {
        self.0[block]
    }

    pub(super) fn is_empty(&self) -> bool {
        !self.0.contains(&true)
    }
}

pub(super) fn returning_blocks(
    body: &LifetimeBody,
    all: &Procs,
    targets: &crate::rules::lifetime_targets::Universe,
) -> Live {
    let stopped: Vec<_> = body
        .blocks
        .iter()
        .map(|b| {
            b.events.iter().any(|e| match e {
                Event::Call {
                    callee,
                    expands: false,
                    ..
                } => all
                    .get(callee)
                    .is_some_and(|s| s.normal_return == Some(false)),
                Event::IndirectCall {
                    callee,
                    allocator: false,
                    ..
                } => {
                    let set = targets.get(body.procedure, *callee);

                    !set.unknown
                        && !set.procedures.is_empty()
                        && set
                            .procedures
                            .iter()
                            .all(|p| all.get(p).is_some_and(|s| s.normal_return == Some(false)))
                }
                _ => false,
            })
        })
        .collect();
    let mut forward = vec![false; body.blocks.len()];
    let mut stack = vec![0];

    while let Some(i) = stack.pop() {
        if !std::mem::replace(&mut forward[i], true) && !stopped[i] {
            stack.extend(&body.blocks[i].successors);
        }
    }

    let incoming = Predecessors::new(body, |from, _| !stopped[from]);

    let mut back = vec![false; body.blocks.len()];
    let mut stack: Vec<_> = body
        .blocks
        .iter()
        .enumerate()
        .filter(|(i, b)| b.normal_return && !stopped[*i])
        .map(|(i, _)| i)
        .collect();

    while let Some(i) = stack.pop() {
        if !std::mem::replace(&mut back[i], true) {
            stack.extend(incoming.of(i));
        }
    }

    for (reached, back) in forward.iter_mut().zip(back) {
        *reached &= back;
    }

    Live(forward)
}

/// The edges into each block that `keep(from, to)` admits, in one buffer, in the order a pass
/// over the blocks and their successors meets them.
struct Predecessors {
    start: Vec<usize>,
    edges: Vec<usize>,
}

impl Predecessors {
    fn new(body: &LifetimeBody, keep: impl Fn(usize, usize) -> bool) -> Self {
        let mut start = vec![0usize; body.blocks.len() + 1];

        for (from, block) in body.blocks.iter().enumerate() {
            for &to in &block.successors {
                if keep(from, to) {
                    start[to + 1] += 1;
                }
            }
        }

        for b in 0..body.blocks.len() {
            start[b + 1] += start[b];
        }

        let mut edges = vec![0usize; start[body.blocks.len()]];
        let mut fill = start.clone();

        for (from, block) in body.blocks.iter().enumerate() {
            for &to in &block.successors {
                if keep(from, to) {
                    edges[fill[to]] = from;
                    fill[to] += 1;
                }
            }
        }

        Self {
            start,
            edges,
        }
    }

    fn of(&self, block: usize) -> &[usize] {
        &self.edges[self.start[block]..self.start[block + 1]]
    }
}

/// The facts of `blocks`, one list for each block of `body`, that hold on every path to a
/// normal return.
pub(super) fn on_every_path<'a, T: Eq + std::hash::Hash>(
    body: &LifetimeBody,
    blocks: &'a [Vec<T>],
) -> Vec<&'a T> {
    let mut facts = Vec::new();
    let mut numbers = HashMap::default();
    let found: Vec<Vec<usize>> = blocks
        .iter()
        .map(|block| {
            block
                .iter()
                .map(|fact| {
                    *numbers.entry(fact).or_insert_with(|| {
                        facts.push(fact);
                        facts.len() - 1
                    })
                })
                .collect()
        })
        .collect();

    if facts.is_empty() {
        return Vec::new();
    }

    // The facts of every path met so far to the start of a block; none met yet is `None`.
    let mut before: Vec<Option<Vec<bool>>> = vec![None; blocks.len()];
    let mut returned: Option<Vec<bool>> = None;
    let mut stack = vec![0];
    // Whether `known` lost a fact that the path of `now` lacks.
    let join = |known: &mut Option<Vec<bool>>, now: &[bool]| match known {
        None => {
            *known = Some(now.to_vec());
            true
        }
        Some(known) => {
            let mut lost = false;

            for (known, &now) in known.iter_mut().zip(now) {
                lost |= *known && !now;
                *known &= now;
            }

            lost
        }
    };

    before[0] = Some(vec![false; facts.len()]);

    while let Some(i) = stack.pop() {
        let mut now = before[i].clone().unwrap();

        for &fact in &found[i] {
            now[fact] = true;
        }

        if body.blocks[i].normal_return {
            join(&mut returned, &now);
        }

        for &next in &body.blocks[i].successors {
            if join(&mut before[next], &now) {
                stack.push(next);
            }
        }
    }

    let returned = returned.unwrap_or_else(|| vec![false; facts.len()]);

    facts
        .into_iter()
        .zip(returned)
        .filter_map(|(fact, holds)| holds.then_some(fact))
        .collect()
}

/// The effects of each block of a body, with the blocks each effect occurs in.
pub(super) struct BlockEffects<'a> {
    blocks: &'a [Vec<(Effect, Vec<super::Site>)>],
    occurs: HashMap<&'a Effect, Vec<usize>>,
}

impl<'a> BlockEffects<'a> {
    pub(super) fn new(blocks: &'a [Vec<(Effect, Vec<super::Site>)>]) -> Self {
        let mut occurs = HashMap::<&Effect, Vec<usize>>::default();

        for (i, block) in blocks.iter().enumerate() {
            for (effect, _) in block {
                let at = occurs.entry(effect).or_default();

                if at.last() != Some(&i) {
                    at.push(i);
                }
            }
        }

        Self {
            blocks,
            occurs,
        }
    }
}

pub(super) fn guaranteed(
    body: &LifetimeBody,
    effects: &BlockEffects<'_>,
    target: &Effect,
) -> Option<Vec<super::Site>> {
    guaranteed_except(body, effects, target, &HashSet::default())
}

pub(super) fn guaranteed_except(
    body: &LifetimeBody,
    effects: &BlockEffects<'_>,
    target: &Effect,
    skipped: &HashSet<(usize, usize)>,
) -> Option<Vec<super::Site>> {
    let mut hit = vec![false; body.blocks.len()];

    for &block in effects.occurs.get(target).into_iter().flatten() {
        hit[block] = true;
    }

    let mut states = vec![0u8; body.blocks.len()];

    states[0] = 1;
    let mut queue = std::collections::VecDeque::from([0]);

    while let Some(i) = queue.pop_front() {
        // A return reached on a path without the effect settles the answer.
        if body.blocks[i].normal_return && states[i] & 1 != 0 && !hit[i] {
            return None;
        }

        let state = if hit[i] {
            2
        } else {
            states[i]
        };

        for &next in &body.blocks[i].successors {
            if skipped.contains(&(i, next)) {
                continue;
            }

            let joined = states[next] | state;

            if joined != states[next] {
                states[next] = joined;
                queue.push_back(next);
            }
        }
    }

    let mut returns = 0;

    for (i, b) in body.blocks.iter().enumerate() {
        if b.normal_return && states[i] != 0 {
            returns += 1;

            if states[i] & 1 != 0 && !hit[i] {
                return None;
            }
        }
    }

    if returns == 0 {
        return None;
    }

    let incoming = Predecessors::new(body, |from, next| {
        states[from] != 0 && !skipped.contains(&(from, next))
    });

    let mut queue: std::collections::VecDeque<_> = body
        .blocks
        .iter()
        .enumerate()
        .filter(|(i, b)| b.normal_return && states[*i] != 0)
        .map(|(i, _)| i)
        .collect();
    let mut seen = HashSet::default();
    let mut witnesses = Vec::new();

    while let Some(i) = queue.pop_front() {
        if !seen.insert(i) {
            continue;
        }

        if hit[i]
            && let Some((_, witness)) = effects.blocks[i].iter().rev().find(|(e, _)| e == target)
        {
            witnesses.push(witness.clone());
        } else {
            queue.extend(incoming.of(i));
        }
    }

    witnesses.sort_by_key(|w| w.first().map(|s| s.order()));
    let mut out = Vec::new();

    for site in witnesses.into_iter().flatten() {
        if !out.contains(&site) {
            out.push(site);
        }
    }

    if out.len() > MAX_CHAIN {
        let tail = out.split_off(out.len() - 3);

        out.truncate(3);
        out.push(super::Site::Cut);
        out.extend(tail);
    }

    Some(out)
}

pub(super) fn sccs(ids: &[ProcId], graph: &HashMap<ProcId, Vec<ProcId>>) -> Vec<Vec<ProcId>> {
    struct Visit<'a> {
        graph: &'a HashMap<ProcId, Vec<ProcId>>,
        clock: usize,
        indices: HashMap<ProcId, usize>,
        low: HashMap<ProcId, usize>,
        stack: Vec<ProcId>,
        active: HashSet<ProcId>,
        out: Vec<Vec<ProcId>>,
    }

    fn visit(v: ProcId, state: &mut Visit<'_>) {
        let index = state.clock;

        state.clock += 1;
        state.indices.insert(v, index);
        state.low.insert(v, index);
        state.stack.push(v);
        state.active.insert(v);

        for &w in &state.graph[&v] {
            if !state.indices.contains_key(&w) {
                visit(w, state);
                state.low.insert(v, state.low[&v].min(state.low[&w]));
            } else if state.active.contains(&w) {
                state.low.insert(v, state.low[&v].min(state.indices[&w]));
            }
        }

        if state.low[&v] == state.indices[&v] {
            let mut component = Vec::new();

            loop {
                let w = state.stack.pop().unwrap();

                state.active.remove(&w);
                component.push(w);

                if w == v {
                    break;
                }
            }

            state.out.push(component);
        }
    }

    let mut state = Visit {
        graph,
        clock: 0,
        indices: HashMap::default(),
        low: HashMap::default(),
        stack: Vec::new(),
        active: HashSet::default(),
        out: Vec::new(),
    };

    for &id in ids {
        if !state.indices.contains_key(&id) {
            visit(id, &mut state);
        }
    }

    state.out
}

/// Blocks that dominate a shared normal-return exit. Immediate dominators keep
/// the retained state linear even for long bodies with many storage fields.
pub(super) fn return_dominators(body: &LifetimeBody) -> Vec<bool> {
    let n = body.blocks.len();
    let mut out = vec![false; n];

    if n == 0 {
        return out;
    }

    let mut edges: Vec<_> = body.blocks.iter().map(|b| b.successors.clone()).collect();

    for (i, b) in body.blocks.iter().enumerate() {
        if b.normal_return {
            edges[i].push(n);
        }
    }

    edges.push(Vec::new());
    let parents = dominators(&edges);
    let Some(mut node) = parents[n] else {
        return out;
    };

    loop {
        out[node] = true;

        if node == 0 {
            break;
        }

        node = parents[node].unwrap();
    }

    out
}

/// Immediate dominators for blocks reachable from entry zero.
pub(super) fn dominators(edges: &[Vec<usize>]) -> Vec<Option<usize>> {
    let n = edges.len();

    if n == 0 {
        return Vec::new();
    }

    let mut predecessors = vec![Vec::new(); n];

    for (i, next) in edges.iter().enumerate() {
        for &to in next {
            predecessors[to].push(i);
        }
    }

    let mut seen = vec![false; n];
    let mut order = Vec::new();
    let mut stack = vec![(0, false)];

    while let Some((node, exit)) = stack.pop() {
        if exit {
            order.push(node);
            continue;
        }

        if std::mem::replace(&mut seen[node], true) {
            continue;
        }

        stack.push((node, true));
        stack.extend(edges[node].iter().rev().map(|&to| (to, false)));
    }

    order.reverse();
    let mut rank = vec![usize::MAX; n];

    for (i, &node) in order.iter().enumerate() {
        rank[node] = i;
    }

    let mut parents = vec![None; n];

    parents[0] = Some(0);

    loop {
        let mut changed = false;

        for &node in order.iter().skip(1) {
            let mut inputs = predecessors[node]
                .iter()
                .copied()
                .filter(|&p| parents[p].is_some());
            let Some(mut parent) = inputs.next() else {
                continue;
            };

            for mut other in inputs {
                while parent != other {
                    if rank[parent] > rank[other] {
                        parent = parents[parent].unwrap();
                    } else {
                        other = parents[other].unwrap();
                    }
                }
            }

            if parents[node] != Some(parent) {
                parents[node] = Some(parent);
                changed = true;
            }
        }

        if !changed {
            break;
        }
    }

    parents
}
