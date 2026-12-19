//! The analysis [`NullChecks::renew`] did before it was one pass over the blocks in reverse
//! post-order, kept to check in debug builds that the pass leaves the same facts: every native
//! backend's tests, and any debug build of a program, compare the two for each function.

use super::{NullChecks, Preds, dominator_tree, refill, reverse_post_order};
use crate::ir::{Func, Inst, Ty, Val, inst_vals, term_uses};

impl NullChecks {
    /// The facts [`NullChecks::renew`] finds for `func`, found the way they were before.
    pub(super) fn reference(func: &Func) -> NullChecks {
        let mut facts = NullChecks::new_empty();
        let enabled = func.null_checks;
        let (vals, slots) = if enabled {
            (func.vals.len(), func.slots.len())
        } else {
            (0, 0)
        };

        facts.enabled = enabled;
        refill(&mut facts.fixed, vals, false);
        refill(&mut facts.slot_addr, vals, 0);
        refill(&mut facts.constant, vals, None);
        refill(&mut facts.derived, vals, (0, 0));
        refill(&mut facts.track, slots, 0);
        refill(&mut facts.learned, vals, super::UNKNOWN);
        refill(&mut facts.accessed, vals, 0);
        refill(&mut facts.accessed_at, vals, 0);
        refill(&mut facts.heads, vals, 0);
        refill(&mut facts.loaded_from, vals, (0, 0));

        if !enabled {
            return facts;
        }

        facts.reference_body(func, slots);
        facts
    }

    fn reference_body(&mut self, func: &Func, slots: usize) {
        let facts = self;

        for v in &func.trusted {
            facts.fixed[v.0 as usize] = true;
        }

        for block in &func.blocks {
            for inst in &block.insts {
                match inst {
                    Inst::SlotAddr {
                        dst,
                        slot,
                    } => facts.slot_addr[dst.0 as usize] = slot.0 + 1,
                    Inst::IConst {
                        dst,
                        value,
                        ..
                    } => facts.constant[dst.0 as usize] = Some(*value),
                    _ => {}
                }
            }
        }

        let mut escaped = vec![false; slots];
        // The slots loaded or stored directly as pointers, in the order the instructions are.
        let mut direct: Vec<u32> = Vec::new();

        for block in &func.blocks {
            let mut escape = |v: Val| {
                if let Some(slot) = facts.slot_addr[v.0 as usize].checked_sub(1) {
                    escaped[slot as usize] = true;
                }
            };

            for inst in &block.insts {
                match inst {
                    Inst::Load {
                        ..
                    } => {}
                    Inst::Store {
                        value, ..
                    } => escape(*value),
                    _ => inst_vals(inst, &mut |_| {}, &mut escape),
                }

                if let Inst::Load {
                    ty: Ty::Ptr,
                    addr,
                    ..
                }
                | Inst::Store {
                    ty: Ty::Ptr,
                    addr,
                    ..
                } = inst
                    && let Some(slot) = facts.slot_addr[addr.0 as usize].checked_sub(1)
                {
                    direct.push(slot);
                }
            }

            term_uses(&block.term, &mut escape);
        }

        // A slot is tracked when it is only loaded and stored directly, and holds a pointer.
        let mut tracked = 0;

        for &slot in &direct {
            if !escaped[slot as usize] && facts.track[slot as usize] == 0 {
                tracked += 1;
                facts.track[slot as usize] = tracked;
            }
        }

        refill(&mut facts.stored_at, tracked as usize, 0);
        refill(&mut facts.known, tracked as usize, super::UNKNOWN);

        let order = reverse_post_order(func);

        facts.reference_find_addresses(func, &order);
        facts.flow = facts.reference_analyse(func, &order, tracked as usize);
        facts.reset();
    }

    /// Mark what is a real address whatever happens at run time, and what is a constant offset
    /// from another pointer.
    fn reference_find_addresses(&mut self, func: &Func, order: &[usize]) {
        for &b in order {
            for inst in &func.blocks[b].insts {
                match inst {
                    Inst::SlotAddr {
                        dst, ..
                    }
                    | Inst::GlobalAddr {
                        dst, ..
                    }
                    | Inst::FuncAddr {
                        dst, ..
                    }
                    | Inst::ForeignAddr {
                        dst, ..
                    } => self.fixed[dst.0 as usize] = true,
                    Inst::PtrAdd {
                        dst,
                        base,
                        offset,
                        ..
                    } => {
                        if self.fixed[base.0 as usize] {
                            self.fixed[dst.0 as usize] = true;
                        } else if let Some(at) = self.constant[offset.0 as usize]
                            && at < super::FIRST_PAGE
                        {
                            let (root, from) = self.root(*base);

                            self.derived[dst.0 as usize] =
                                (root as u32 + 1, from.saturating_add(at as u32));
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// Dominators, and what the tracked variables hold at the start of each block.
    fn reference_analyse(&mut self, func: &Func, order: &[usize], tracked: usize) -> super::Flow {
        let count = func.blocks.len();
        let preds = Preds::of(func, order);

        let mut number = vec![usize::MAX; count];

        for (i, &b) in order.iter().enumerate() {
            number[b] = i;
        }

        // With no edge back to an earlier block, each block's predecessors are settled before it
        // is reached in reverse post-order, so one pass finds everything and a second would only
        // confirm it.
        let acyclic = order.iter().all(|&b| {
            preds
                .of_block(b)
                .iter()
                .all(|&p| number[p as usize] < number[b])
        });
        let (first, last) = dominator_tree(order, &preds, count, acyclic);
        let mut flow = super::Flow {
            first,
            last,
            tracked,
            entry: Vec::new(),
            rounds: 0,
        };

        if tracked == 0
            || order.len() < 2
            || tracked.saturating_mul(count) > super::MAX_FLOW_ENTRIES
        {
            flow.entry = vec![super::UNKNOWN; tracked * count];
            return flow;
        }

        // Start from every variable holding a known pointer, except at the entry, and take away
        // what some path does not provide until nothing changes.
        flow.entry = vec![0; tracked * count];
        flow.entry[..tracked].fill(super::UNKNOWN);

        let mut out = vec![0u32; tracked * count];
        let mut met = vec![0u32; tracked];
        let mut changed = true;

        self.flow = flow;

        for round in 0.. {
            if !changed || (acyclic && round == 1) {
                break;
            }

            if round == super::MAX_ROUNDS {
                // No fixed point in sight: promise nothing.
                self.flow.entry.fill(super::UNKNOWN);
                self.reset();

                break;
            }

            changed = false;
            self.flow.rounds += 1;
            self.reset();

            for &b in order {
                if b != 0 {
                    met.fill(0);

                    for &p in preds.of_block(b) {
                        for (m, o) in met.iter_mut().zip(&out[p as usize * tracked..]) {
                            *m = (*m).max(*o);
                        }
                    }

                    let entry = &mut self.flow.entry[b * tracked..(b + 1) * tracked];

                    if entry != met.as_slice() {
                        entry.copy_from_slice(&met);
                        changed = true;
                    }
                }

                self.enter_block(crate::ir::BlockId(b as u32), false);

                for inst in &func.blocks[b].insts {
                    self.step(inst);
                }

                out[b * tracked..(b + 1) * tracked].copy_from_slice(&self.known);
            }
        }

        std::mem::take(&mut self.flow)
    }
}
