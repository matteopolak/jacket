//! On-demand reverse product graph: value-copy provenance x whether an invalidation was
//! crossed. BFS picks a shortest witness; a trimmed DAG counts alternatives, or a cycle
//! establishes infinitely many walks. None of this memory is retained in the fixed point.
use super::region::States;
use super::sweep::{Before, Renewal, Sweep};
use super::{Cx, Finding, HashMap, HashSet, Model, Op, Span, VecDeque};

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
struct Node {
    block: usize,
    cell: usize,
    bad: bool,
}

pub(super) fn strict_path(
    sweep: &Sweep<'_>,
    reachable: &States<'_>,
    at: usize,
    cell: usize,
    invalidators: &[Span],
) -> (Vec<(Span, bool)>, String) {
    let blocks = &sweep.model.built.blocks;
    let start = Node {
        block: at,
        cell,
        bad: invalidators.is_empty(),
    };
    let mut ids = HashMap::from_iter([(start, 0)]);
    let mut nodes = vec![start];
    let mut edges = vec![Vec::new()];
    let mut previous = vec![None];
    let mut terminal = vec![false];
    let mut queue = VecDeque::from([0]);
    let mut shortest = None;

    while let Some(id) = queue.pop_front() {
        let node = nodes[id];

        if terminal[id] {
            continue;
        }

        for &p in reachable
            .predecessors(node.block)
            .iter()
            .filter(|&&p| reachable.get(p).is_some())
        {
            let op = &blocks[p].op;
            let (cell, origin) = match sweep.before(p, node.cell) {
                Before::Cell(cell) => (cell, false),
                Before::Start(_) => (node.cell, true),
                Before::Nothing => continue,
            };

            // A live pointer does not follow its place into new storage.
            if !node.bad
                && let Op::Replace(place) = op
                && (!matches!(sweep.renewal(*place), Renewal::Other)
                    || sweep.model.places.unresolved(*place))
            {
                continue;
            }

            let ended = matches!(op, Op::End(end) if invalidators.contains(&end.span));
            let before = Node {
                block: p,
                cell,
                bad: node.bad || ended,
            };

            if origin && !before.bad {
                continue;
            }

            let next = if let Some(&n) = ids.get(&before) {
                n
            } else {
                let n = nodes.len();

                ids.insert(before, n);
                nodes.push(before);
                edges.push(Vec::new());
                previous.push(Some(id));
                terminal.push(origin);
                queue.push_back(n);
                n
            };

            edges[id].push(next);

            if origin && shortest.is_none() {
                shortest = Some(next);
            }
        }
    }

    let Some(mut id) = shortest else {
        return (Vec::new(), "no additional reconstructed bad path".into());
    };
    let mut path = vec![id];

    while let Some(p) = previous[id] {
        path.push(p);
        id = p;
    }

    let mut seen_decisions = HashSet::default();
    let decisions = path
        .windows(2)
        .filter_map(|pair| match blocks[nodes[pair[0]].block].op {
            Op::Decision(span, yes, no, ..) => {
                let next = nodes[pair[1]].block;

                if next == yes {
                    Some((span, true))
                } else if next == no {
                    Some((span, false))
                } else {
                    None
                }
            }
            _ => None,
        })
        .filter(|decision| seen_decisions.insert(*decision))
        .collect();

    (decisions, alternatives(&edges, &terminal))
}

pub(super) fn alternatives(edges: &[Vec<usize>], terminal: &[bool]) -> String {
    let mut incoming = vec![Vec::new(); edges.len()];

    for (a, next) in edges.iter().enumerate() {
        for &b in next {
            incoming[b].push(a);
        }
    }

    let mut useful = vec![false; edges.len()];
    let mut queue: VecDeque<_> = terminal
        .iter()
        .enumerate()
        .filter_map(|(i, t)| t.then_some(i))
        .collect();

    while let Some(i) = queue.pop_front() {
        if !useful[i] {
            useful[i] = true;
            queue.extend(&incoming[i]);
        }
    }

    let mut indegree = vec![0; edges.len()];

    for (a, next) in edges.iter().enumerate() {
        if useful[a] {
            for &b in next {
                if useful[b] {
                    indegree[b] += 1;
                }
            }
        }
    }

    let mut queue: VecDeque<_> = (0..edges.len())
        .filter(|&i| useful[i] && indegree[i] == 0)
        .collect();
    let mut ways = vec![0u64; edges.len()];

    ways[0] = 1;
    let mut visited = 0;

    while let Some(i) = queue.pop_front() {
        visited += 1;

        for &next in &edges[i] {
            if useful[next] {
                ways[next] = ways[next].saturating_add(ways[i]);
                indegree[next] -= 1;

                if indegree[next] == 0 {
                    queue.push_back(next);
                }
            }
        }
    }

    if visited != useful.iter().filter(|&&x| x).count() {
        return "infinitely many additional bad walks through a loop".into();
    }

    let total = ways
        .iter()
        .zip(terminal)
        .filter(|(_, t)| **t)
        .fold(0u64, |a, (&b, _)| a.saturating_add(b));

    format!(
        "{} other bad path{}",
        total.saturating_sub(1),
        if total == 2 {
            ""
        } else {
            "s"
        }
    )
}

pub(super) fn targets(cx: &Cx, model: &Model<'_>, invalidators: &[Span], report: &mut Finding) {
    for block in &model.built.blocks {
        let Op::Indirect(set, span) = &block.op else {
            continue;
        };

        if !invalidators.contains(span) {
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
        } else if set.unknown {
            report.message.push_str("; this procedure value includes Unknown (strict mode assumes argument-reachable invalidation)");
        } else {
            report.message.push_str(&format!("; possible targets of `{callee}`: {names}; the labelled chain identifies an invalidating target"));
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
