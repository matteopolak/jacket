//! Irreducible control flow made reducible, for the structuring of `cfg.rs`.
//!
//! Jai has no `goto`, so the front end's functions are reducible. The green-thread rewrite of a
//! WASI program that starts threads (`jaic::ir::green`) is not: a procedure that is rewinding
//! jumps from its entry straight to the call it left, which may be inside a loop that is then
//! entered both at its header and at that call. Structured wasm needs one way into each loop.
//!
//! [`make_reducible`] finds the loops as strongly connected components of the block graph. A loop
//! with more than one entry gets a dispatcher: every edge into one of its entries, from outside or
//! from inside the loop, goes through a new block that stores the entry's number in a slot and
//! jumps to the dispatcher, which switches on it to the entry. The dispatcher is then the loop's
//! only entry, and the loops nested in it are made reducible the same way. A value the entries
//! read is still written before any edge reaches them, as before; the wasm lowering keeps every
//! value in a local of the function, so the extra block on the way changes nothing it reads.

use jaic::ir::{Block, BlockId, Func, Inst, Slot, SlotId, Term, Ty, Val};

/// Makes `func`'s block graph reducible, adding a dispatcher to each loop with more than one
/// entry. Whether it changed anything; `false` also when the entry block itself is a loop entry,
/// which the IR cannot route through a dispatcher (the structuring reports it).
pub fn make_reducible(func: &mut Func) -> bool {
    let reachable = reachable(func);
    let mut changed = false;
    // Regions still to look at: the reachable blocks, then each loop's blocks without its header.
    let mut work: Vec<Vec<u32>> = vec![
        (0..func.blocks.len() as u32)
            .filter(|&b| reachable[b as usize])
            .collect(),
    ];

    while let Some(region) = work.pop() {
        for scc in loops(func, &region) {
            let inside = membership(func.blocks.len(), &scc);
            let entries = entries(func, &scc, &inside);
            let mut body = scc.clone();

            let header = if entries.len() > 1 {
                if entries.contains(&0) {
                    return changed;
                }

                changed = true;

                let (dispatcher, edges) = dispatch(func, &entries, &inside);

                body.extend(edges);
                dispatcher
            } else {
                entries[0]
            };

            body.retain(|&b| b != header);

            if !body.is_empty() {
                work.push(body);
            }
        }
    }

    changed
}

/// The blocks the entry reaches.
fn reachable(func: &Func) -> Vec<bool> {
    let mut seen = vec![false; func.blocks.len()];
    let mut stack = vec![0u32];

    while let Some(b) = stack.pop() {
        if func.blocks.is_empty() || std::mem::replace(&mut seen[b as usize], true) {
            continue;
        }

        func.blocks[b as usize]
            .term
            .for_each_successor(|s| stack.push(s.0));
    }

    seen
}

fn membership(len: usize, blocks: &[u32]) -> Vec<bool> {
    let mut inside = vec![false; len];

    for &b in blocks {
        inside[b as usize] = true;
    }

    inside
}

/// The strongly connected components of the graph `region` induces that are loops: more than
/// one block, or one that jumps to itself (Tarjan's algorithm, with an explicit stack).
fn loops(func: &Func, region: &[u32]) -> Vec<Vec<u32>> {
    const UNSEEN: u32 = u32::MAX;
    let inside = membership(func.blocks.len(), region);
    let succs = |b: u32| {
        let mut out = Vec::new();

        func.blocks[b as usize].term.for_each_successor(|s| {
            if inside[s.0 as usize] {
                out.push(s.0);
            }
        });
        out
    };
    let len = func.blocks.len();
    let (mut index, mut low, mut on_stack) = (vec![UNSEEN; len], vec![0u32; len], vec![false; len]);
    let (mut next, mut stack, mut out) = (0u32, Vec::new(), Vec::new());

    for &root in region {
        if index[root as usize] != UNSEEN {
            continue;
        }

        // (block, its successors, how many of them are done)
        let mut calls = vec![(root, succs(root), 0usize)];

        index[root as usize] = next;
        low[root as usize] = next;
        next += 1;
        stack.push(root);
        on_stack[root as usize] = true;

        while let Some((b, ss, k)) = calls.last_mut() {
            let b = *b;

            if let Some(&s) = ss.get(*k) {
                *k += 1;

                if index[s as usize] == UNSEEN {
                    index[s as usize] = next;
                    low[s as usize] = next;
                    next += 1;
                    stack.push(s);
                    on_stack[s as usize] = true;
                    calls.push((s, succs(s), 0));
                } else if on_stack[s as usize] {
                    low[b as usize] = low[b as usize].min(index[s as usize]);
                }

                continue;
            }

            calls.pop();

            if let Some(&(parent, ..)) = calls.last() {
                low[parent as usize] = low[parent as usize].min(low[b as usize]);
            }

            if low[b as usize] == index[b as usize] {
                let mut scc = Vec::new();

                while let Some(w) = stack.pop() {
                    on_stack[w as usize] = false;
                    scc.push(w);

                    if w == b {
                        break;
                    }
                }

                let self_loop = scc.len() == 1 && succs(b).contains(&b);

                if scc.len() > 1 || self_loop {
                    scc.sort_unstable();
                    out.push(scc);
                }
            }
        }
    }

    out
}

/// The blocks of the loop `scc` that are entered from outside it (or are the function's entry).
fn entries(func: &Func, scc: &[u32], inside: &[bool]) -> Vec<u32> {
    let mut entered = vec![false; func.blocks.len()];

    entered[0] = inside[0];

    for (b, block) in func.blocks.iter().enumerate() {
        if inside[b] {
            continue;
        }

        block.term.for_each_successor(|s| {
            if inside[s.0 as usize] {
                entered[s.0 as usize] = true;
            }
        });
    }

    scc.iter()
        .copied()
        .filter(|&b| entered[b as usize])
        .collect()
}

/// Routes every edge into one of `entries` through a new dispatcher block: its id, and the new
/// edge blocks of the edges that come from inside the loop (`inside`), which are now its blocks.
fn dispatch(func: &mut Func, entries: &[u32], inside: &[bool]) -> (u32, Vec<u32>) {
    let slot = SlotId(func.slots.len() as u32);

    func.slots.push(Slot {
        size: 4,
        align: 4,
    });

    let val = |func: &mut Func, ty: Ty| {
        func.vals.push(ty);
        Val(func.vals.len() as u32 - 1)
    };
    let dispatcher = func.blocks.len() as u32;
    let (addr, label) = (val(func, Ty::Ptr), val(func, Ty::I32));

    func.blocks.push(Block::new(
        vec![
            Inst::SlotAddr {
                dst: addr,
                slot,
            },
            Inst::Load {
                dst: label,
                ty: Ty::I32,
                addr,
            },
        ],
        Term::Switch {
            value: label,
            ty: Ty::I32,
            cases: entries
                .iter()
                .enumerate()
                .map(|(k, &e)| (k as u64, BlockId(e)))
                .collect(),
            default: BlockId(entries[0]),
        },
    ));

    let mut within = Vec::new();

    // Every edge into an entry, from any block but the new ones, now stores its number first.
    for b in 0..dispatcher as usize {
        let mut targets = Vec::new();

        func.blocks[b]
            .term
            .for_each_successor(|s| targets.push(s.0));

        for target in targets {
            let Some(k) = entries.iter().position(|&e| e == target) else {
                continue;
            };

            // An edge from inside the loop to its own entry, or from outside: both go round.
            let (addr, number) = (val(func, Ty::Ptr), val(func, Ty::I32));
            let edge = func.blocks.len() as u32;

            if inside.get(b).copied().unwrap_or(false) {
                within.push(edge);
            }

            func.blocks.push(Block::new(
                vec![
                    Inst::SlotAddr {
                        dst: addr,
                        slot,
                    },
                    Inst::IConst {
                        dst: number,
                        ty: Ty::I32,
                        value: k as u64,
                    },
                    Inst::Store {
                        ty: Ty::I32,
                        addr,
                        value: number,
                    },
                ],
                Term::Jump(BlockId(dispatcher)),
            ));
            retarget(&mut func.blocks[b].term, target, edge);
        }
    }

    (dispatcher, within)
}

/// Points the first edge of `term` that goes to `from` at `to` instead.
fn retarget(term: &mut Term, from: u32, to: u32) {
    let swap = |b: &mut BlockId| {
        if b.0 == from {
            b.0 = to;
            true
        } else {
            false
        }
    };

    match term {
        Term::Jump(b) => {
            swap(b);
        }
        Term::Branch {
            then_block,
            else_block,
            ..
        } => {
            if !swap(then_block) {
                swap(else_block);
            }
        }
        Term::Switch {
            cases,
            default,
            ..
        } => {
            if !cases.iter_mut().any(|c| swap(&mut c.1)) {
                swap(default);
            }
        }
        Term::Ret(_) | Term::Unreachable => {}
    }
}
