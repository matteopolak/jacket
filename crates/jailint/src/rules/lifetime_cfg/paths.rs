//! Bounded path specialization over the lowered lifetime operations.
use std::rc::Rc;

use super::{Block, HashMap, LifetimeBody, Op};

/// Specialize only the analysis CFG, keeping semantic definitions and summaries unique.
/// Immutable private predicates need no alias invalidation; a bounded product retains
/// correlations between repeated tests without changing the compiler's executable IR.
pub(super) fn feasible_paths(blocks: Vec<Block>, body: &LifetimeBody) -> Vec<Block> {
    specialize(blocks, body, true)
}

fn specialize(mut blocks: Vec<Block>, body: &LifetimeBody, scalar: bool) -> Vec<Block> {
    let controls = super::controls::Controls::new(&body.controls);

    if scalar {
        for (i, insts) in body.controls.blocks.iter().enumerate() {
            if !insts.is_empty() {
                blocks[i].op = Op::Control(i);
            }
        }
    }

    let predicates: HashMap<_, _> = body
        .boolean_branches
        .iter()
        .map(|&(condition, slot, inverted)| (condition, (slot, inverted)))
        .collect();
    let mut counts = HashMap::<jaic::ir::Val, usize>::default();

    for &(slot, _) in predicates.values() {
        *counts.entry(slot).or_default() += 1;
    }

    let mut slots: Vec<_> = counts
        .into_iter()
        .filter_map(|(slot, n)| (n > 1).then_some(slot))
        .collect();

    slots.sort_unstable_by_key(|v| v.0);

    if slots.is_empty() && (!scalar || body.controls.slots.is_empty()) {
        return blocks;
    }

    let ids: HashMap<_, _> = slots.into_iter().enumerate().map(|(i, v)| (v, i)).collect();
    // A state is its block, what the tests so far imply and the private integers. The last two
    // are interned, so a state costs three words however many slots there are.
    let mut implied = Interner::<u8>::default();
    let mut integers = Interner::<Option<u64>>::default();
    let initial = (
        0usize,
        implied.id(&vec![0u8; ids.len()]),
        integers.id(&controls.initial()),
    );
    let mut seen = HashMap::from_iter([(initial, 0)]);
    let mut pending = vec![initial];
    let mut out = Vec::new();
    let mut edge_scratch = Vec::new();
    let mut number_scratch = Vec::new();
    let limit = blocks
        .len()
        .saturating_mul(if scalar {
            128
        } else {
            4
        })
        .clamp(64, 65536);

    for cursor in 0.. {
        let Some(&(original, state, numbers_before)) = pending.get(cursor) else {
            break;
        };

        if jaic::interrupt::should_stop() {
            return blocks;
        }

        let mut numbers = numbers_before;

        if scalar && let Op::Control(i) = blocks[original].op {
            number_scratch.clear();
            number_scratch.extend_from_slice(integers.get(numbers_before));
            controls.apply(i, &mut number_scratch);
            numbers = integers.id(&number_scratch);
        }

        let mut block = Block {
            op: blocks[original].op.clone(),
            next: Vec::new(),
            site: blocks[original].site,
        };
        let mut remap = Vec::new();

        for &next in &blocks[original].next {
            if scalar
                && let Op::Decision(_, yes, no, _, condition) = block.op
                && yes != no
            {
                if let Some(truth) = controls.condition(condition, integers.get(numbers)) {
                    if (next == yes) != truth {
                        continue;
                    }
                } else if controls.numeric_condition(condition) {
                    return specialize(blocks, body, false);
                }
            }

            let mut edge = state;

            if let Op::Decision(_, yes, no, _, condition) = block.op
                && yes != no
                && let Some(&(slot, inverted)) = predicates.get(&condition)
                && let Some(&slot) = ids.get(&slot)
            {
                let truth = (next == yes) ^ inverted;
                let known = if truth {
                    2
                } else {
                    1
                };
                let before = implied.get(state)[slot];

                if before != 0 && before != known {
                    continue;
                }

                if before != known {
                    edge_scratch.clear();
                    edge_scratch.extend_from_slice(implied.get(state));
                    edge_scratch[slot] = known;
                    edge = implied.id(&edge_scratch);
                }
            }

            let key = (next, edge, numbers);
            let id = if let Some(&id) = seen.get(&key) {
                id
            } else {
                if pending.len() >= limit {
                    return if scalar {
                        specialize(blocks, body, false)
                    } else {
                        blocks
                    };
                }

                let id = pending.len();

                seen.insert(key, id);
                pending.push(key);
                id
            };

            block.next.push(id);
            remap.push((next, id));
        }

        if let Op::Decision(_, yes, no, ..) = &mut block.op {
            let find = |to: usize| remap.iter().find(|r| r.0 == to).map(|r| r.1);

            *yes = find(*yes).unwrap_or(cursor);
            *no = find(*no).unwrap_or(cursor);
        }

        out.push(block);
    }

    out
}

/// Slices stored once each and named by a small number.
struct Interner<T> {
    ids: HashMap<Rc<[T]>, u32>,
    values: Vec<Rc<[T]>>,
}

impl<T> Default for Interner<T> {
    fn default() -> Self {
        Self {
            ids: HashMap::default(),
            values: Vec::new(),
        }
    }
}

impl<T: Clone + Eq + std::hash::Hash> Interner<T> {
    /// The number of `value`, which is the same for equal slices.
    fn id(&mut self, value: &[T]) -> u32 {
        if let Some(&id) = self.ids.get(value) {
            return id;
        }

        let id = self.values.len() as u32;
        let stored: Rc<[T]> = value.into();

        self.values.push(stored.clone());
        self.ids.insert(stored, id);
        id
    }

    /// The slice numbered `id`.
    fn get(&self, id: u32) -> &[T] {
        &self.values[id as usize]
    }
}
