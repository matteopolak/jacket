//! Known local array bounds refine a growth contract without assuming every add reallocates.
use std::collections::BTreeMap;

use super::region::Graph;
use super::{Block, Cx, End, Event, HashMap, LifetimeBody, Op, Span, VecDeque, What};

#[derive(Clone, Copy, Debug)]
pub(super) enum Change {
    Append,
    UnknownAppend,
    Reserve(u64),
}

pub(super) fn refine(cx: &Cx, body: &LifetimeBody, blocks: &mut [Block]) {
    let calls: HashMap<Span, Change> = body
        .blocks
        .iter()
        .flat_map(|b| &b.events)
        .filter_map(|event| {
            let Event::Call {
                callee,
                args,
                span,
                ..
            } = event
            else {
                return None;
            };
            let proc = &cx.compiler.pr.procs[callee.0 as usize];

            // A procedure with no file (one an edit replaced, or one the compiler made) is not the stdlib's.
            let file = cx.compiler.src.sources.try_get(proc.span.file)?;

            if !file
                .path
                .to_string()
                .replace('\\', "/")
                .ends_with("/Basic/arrays.jai")
            {
                return None;
            }

            let change = if cx.compiler.proc_has_note(*callee, "AddsToArray") {
                Change::Append
            } else if proc.name.as_str() == "array_add" {
                Change::UnknownAppend
            } else if proc.name.as_str() == "array_reserve" {
                Change::Reserve(args.iter().find(|a| a.formal == 1)?.constant?)
            } else {
                return None;
            };
            Some((*span, change))
        })
        .collect();

    for block in blocks.iter_mut() {
        if let Op::End(End {
            what: What::Buffer(region),
            sure: true,
            span,
        }) = block.op
            && let Some(&change) = calls.get(&span)
        {
            block.op = Op::Capacity(region, change, span);
        }
    }

    // The blocks that say something about each region, and those that forget every one.
    let mut own = BTreeMap::<usize, Vec<usize>>::new();
    let mut capacities = BTreeMap::<usize, Vec<usize>>::new();
    let mut barriers = Vec::new();

    for (i, block) in blocks.iter().enumerate() {
        match block.op {
            Op::EmptyArray(r)
            | Op::Replace(r)
            | Op::End(End {
                what: What::Buffer(r) | What::Reachable(r) | What::Elements(r, _),
                ..
            }) => own.entry(r).or_default().push(i),
            Op::Capacity(r, ..) => {
                own.entry(r).or_default().push(i);
                capacities.entry(r).or_default().push(i);
            }
            Op::Barrier => barriers.push(i),
            _ => {}
        }
    }

    if capacities.is_empty() {
        return;
    }

    let graph = Graph::new(blocks);
    let barriers = graph.numbers(barriers);

    for (region, adds) in capacities {
        let own = graph.numbers(own.remove(&region).unwrap_or_default());
        // Equal incoming facts survive joins. Loops or rebinding widen to unknown. A region's
        // walk passes over the blocks that say nothing about it.
        let start = graph.land(0, Some(&own), &barriers);
        let mut states = HashMap::default();

        states.insert(start, None);
        let mut queue = VecDeque::from([start]);

        while let Some(i) = queue.pop_front() {
            let mut state: Option<(u64, u64)> = states[&i];

            match blocks[i].op {
                Op::EmptyArray(r) if r == region => state = Some((0, 0)),
                Op::Replace(r)
                | Op::End(End {
                    what: What::Buffer(r) | What::Reachable(r),
                    ..
                }) if r == region => {
                    state = None;
                }
                Op::End(End {
                    what: What::Elements(r, _),
                    span,
                    ..
                }) if r == region && !calls.contains_key(&span) => {
                    state = None;
                }
                Op::Barrier => state = None,
                Op::Capacity(r, change, _) if r == region => {
                    state = state.and_then(|(count, capacity)| match change {
                        Change::Append => Some((
                            count.checked_add(1)?,
                            if count >= capacity {
                                capacity.checked_mul(2)?.max(8)
                            } else {
                                capacity
                            },
                        )),
                        Change::Reserve(n) => Some((count, capacity.max(n))),
                        Change::UnknownAppend => None,
                    });
                }
                _ => {}
            }

            // There is nothing left for a barrier to forget once the region is unknown.
            let clearing: &[usize] = if state.is_some() {
                &barriers
            } else {
                &[]
            };

            for &next in &blocks[i].next {
                let next = graph.land(next, Some(&own), clearing);
                let old = states.get(&next).copied();
                let joined = match old {
                    None => state,
                    Some(old) if old == state => old,
                    Some(_) => None,
                };

                if old != Some(joined) {
                    states.insert(next, joined);
                    queue.push_back(next);
                }
            }
        }

        for i in adds {
            let Op::Capacity(r, change, span) = blocks[i].op else {
                continue;
            };
            let room = matches!(change, Change::UnknownAppend)
                || states.get(&i).copied().flatten().is_some_and(
                    |(count, capacity)| match change {
                        Change::Append => count < capacity,
                        Change::Reserve(n) => n <= capacity,
                        Change::UnknownAppend => true,
                    },
                );

            blocks[i].op = if room {
                Op::may_end(What::Buffer(r), span)
            } else {
                Op::ends(What::Buffer(r), span)
            };
        }
    }
}
