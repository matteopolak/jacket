//! Which loads, stores and copies of a function native code must null-check
//! (`Func::null_checks`), shared by the native backends.
//!
//! A backend lowers a function's blocks in its own order and tells [`NullChecks`] what each
//! instruction does; [`NullChecks::check`] then says whether an access through an address needs
//! a check that can fail. An address needs none when it is
//!
//! - the address of a slot, global, function or stack allocation, or a small constant offset from
//!   one;
//! - a pointer an earlier access went through, in the same block or in a block that dominates
//!   this one (a value is defined once, so what held at the access holds after it). An access at
//!   a field offset only vouches for the same or a larger offset: a pointer that passed at
//!   `p + 5000` says nothing about `p + 8`;
//! - a pointer loaded from a local variable that holds one already, or that held what was loaded
//!   when an access through it passed. A variable is tracked while its address is used for
//!   nothing but direct loads and stores (`escaped` otherwise): any write might change the
//!   others. What each tracked variable holds at the start of a block is the meet of the ends of
//!   the blocks that lead to it, found once per function before the first block is lowered.
//!
//! What is known about a pointer `p` is the smallest offset `k` for which `p + k` is known not
//! to be in the first page: 0 means `p` itself is a real address.
use super::{BlockId, Func, Inst, Ty, Val, inst_vals, term_uses};

/// The null-check state of one function while it is lowered.
pub struct NullChecks {
    /// The function checks its accesses at all.
    enabled: bool,
    /// Per `Val`: holds a real address (a slot, global, function or trusted value, or an offset
    /// into one).
    fixed: Vec<bool>,
    /// Per `Val`: 1 + the slot it is the address of (0: not a slot address).
    slot_addr: Vec<u32>,
    /// Per `Val`: the value of an integer constant.
    constant: Vec<Option<u64>>,
    /// Per `Val`: 1 + the pointer it is a small constant offset from, and that offset (0: it is
    /// not). A chain of offsets leads to the first pointer.
    derived: Vec<(u32, u32)>,
    /// Per slot: 1 + its number among the tracked slots (0: not tracked).
    track: Vec<u32>,
    /// What flows between the blocks.
    flow: Flow,
    /// Per `Val`: what is known about it from the variable it was loaded from.
    learned: Vec<u32>,
    /// Per `Val`: the epoch in which an access went through it, and the smallest offset of those.
    accessed: Vec<u32>,
    accessed_at: Vec<u32>,
    /// Per `Val`: the newest of the accesses through it that were in different blocks (1 + index
    /// into `nodes`, 0: none).
    heads: Vec<u32>,
    /// (block, smallest offset, next) of those lists.
    nodes: Vec<(u32, u32, u32)>,
    /// Per `Val`: 1 + the tracked variable it was loaded from, and the time of the load.
    loaded_from: Vec<(u32, u32)>,
    /// Counts blocks entered afresh, loads and stores.
    clock: u32,
    /// The time the last block was entered afresh: loads before it say nothing about what the
    /// variables hold now.
    barrier: u32,
    /// Per tracked slot: the time of the last store to it.
    stored_at: Vec<u32>,
    /// Per tracked slot: what is known about the pointer it holds now.
    known: Vec<u32>,
    /// Counts blocks entered afresh; a fact stamped with the current one holds in the current
    /// block and the blocks that continue it.
    epoch: u32,
    /// The block being lowered.
    block: u32,
}

/// Dominance and the state of the tracked variables at the start of each block.
#[derive(Default)]
struct Flow {
    /// Per block: preorder number in the dominator tree, and the last number below it
    /// (`u32::MAX` for an unreachable block).
    first: Vec<u32>,
    last: Vec<u32>,
    /// Number of tracked slots.
    tracked: usize,
    /// Per block, `tracked` entries: what is known about the pointer each tracked slot holds.
    entry: Vec<u32>,
    /// Passes over the blocks it took to find `entry`.
    rounds: u32,
}

impl Flow {
    fn dominates(&self, a: u32, b: u32) -> bool {
        match (self.first.get(a as usize), self.first.get(b as usize)) {
            (Some(&fa), Some(&fb)) if fa != u32::MAX && fb != u32::MAX => {
                fa <= fb && fb <= self.last[a as usize]
            }
            _ => false,
        }
    }
}

/// Offsets below this from a real address stay out of the never-mapped first page.
const FIRST_PAGE: u64 = 4096;

/// Nothing is known.
const UNKNOWN: u32 = u32::MAX;

/// Passes over the blocks before what the variables hold across them is given up.
const MAX_ROUNDS: usize = 16;

/// More entries than this and what the variables hold across blocks is not tracked.
const MAX_FLOW_ENTRIES: usize = 1 << 22;

impl NullChecks {
    /// The state at the start of `func`. A function without null checks keeps no facts.
    pub fn new(func: &Func) -> Self {
        let enabled = func.null_checks;
        let (vals, slots) = if enabled {
            (func.vals.len(), func.slots.len())
        } else {
            (0, 0)
        };
        let mut facts = NullChecks {
            enabled,
            fixed: vec![false; vals],
            slot_addr: vec![0; vals],
            constant: vec![None; vals],
            derived: vec![(0, 0); vals],
            track: vec![0; slots],
            flow: Flow::default(),
            learned: vec![UNKNOWN; vals],
            accessed: vec![0; vals],
            accessed_at: vec![0; vals],
            heads: vec![0; vals],
            nodes: Vec::new(),
            loaded_from: vec![(0, 0); vals],
            clock: 0,
            barrier: 0,
            stored_at: Vec::new(),
            known: Vec::new(),
            epoch: 0,
            block: 0,
        };

        if !enabled {
            return facts;
        }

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
            }

            term_uses(&block.term, &mut escape);
        }

        // A slot is tracked when it is only loaded and stored directly, and holds a pointer.
        let mut tracked = 0;

        for block in &func.blocks {
            for inst in &block.insts {
                let (Inst::Load {
                    ty: Ty::Ptr,
                    addr,
                    ..
                }
                | Inst::Store {
                    ty: Ty::Ptr,
                    addr,
                    ..
                }) = inst
                else {
                    continue;
                };

                if let Some(slot) = facts.slot_addr[addr.0 as usize].checked_sub(1)
                    && !escaped[slot as usize]
                    && facts.track[slot as usize] == 0
                {
                    tracked += 1;
                    facts.track[slot as usize] = tracked;
                }
            }
        }

        facts.stored_at = vec![0; tracked as usize];
        facts.known = vec![UNKNOWN; tracked as usize];

        let order = reverse_post_order(func);

        facts.find_addresses(func, &order);
        facts.flow = facts.analyse(func, &order, tracked as usize);
        facts.reset();
        facts
    }

    /// The pointer `v` is a constant offset from, and the offset (`v` itself and 0 if it is not).
    fn root(&self, v: Val) -> (usize, u32) {
        match self.derived[v.0 as usize] {
            (0, _) => (v.0 as usize, 0),
            (root, at) => (root as usize - 1, at),
        }
    }

    /// Mark what is a real address whatever happens at run time, and what is a constant offset
    /// from another pointer.
    fn find_addresses(&mut self, func: &Func, order: &[usize]) {
        for &b in order {
            for inst in &func.blocks[b].insts {
                match inst {
                    Inst::SlotAddr {
                        dst, ..
                    }
                    | Inst::StackAlloc {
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
                            && at < FIRST_PAGE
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
    fn analyse(&mut self, func: &Func, order: &[usize], tracked: usize) -> Flow {
        let count = func.blocks.len();
        let mut preds: Vec<Vec<u32>> = vec![Vec::new(); count];

        for &b in order {
            for next in func.blocks[b].term.successors() {
                preds[next.0 as usize].push(b as u32);
            }
        }

        let mut number = vec![usize::MAX; count];

        for (i, &b) in order.iter().enumerate() {
            number[b] = i;
        }

        // With no edge back to an earlier block, each block's predecessors are settled before it
        // is reached in reverse post-order, so one pass finds everything and a second would only
        // confirm it.
        let acyclic = order
            .iter()
            .all(|&b| preds[b].iter().all(|&p| number[p as usize] < number[b]));
        let (first, last) = dominator_tree(order, &preds, count, acyclic);
        let mut flow = Flow {
            first,
            last,
            tracked,
            entry: Vec::new(),
            rounds: 0,
        };

        if tracked == 0 || order.len() < 2 || tracked.saturating_mul(count) > MAX_FLOW_ENTRIES {
            flow.entry = vec![UNKNOWN; tracked * count];
            return flow;
        }

        // Start from every variable holding a known pointer, except at the entry, and take away
        // what some path does not provide until nothing changes.
        flow.entry = vec![0; tracked * count];
        flow.entry[..tracked].fill(UNKNOWN);

        let mut out = vec![0u32; tracked * count];
        let mut met = vec![0u32; tracked];
        let mut changed = true;

        self.flow = flow;

        for round in 0.. {
            if !changed || (acyclic && round == 1) {
                break;
            }

            if round == MAX_ROUNDS {
                // No fixed point in sight: promise nothing.
                self.flow.entry.fill(UNKNOWN);
                self.reset();

                break;
            }

            changed = false;
            self.flow.rounds += 1;
            self.reset();

            for &b in order {
                if b != 0 {
                    met.fill(0);

                    for &p in &preds[b] {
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

                self.enter_block(BlockId(b as u32), false);

                for inst in &func.blocks[b].insts {
                    self.step(inst);
                }

                out[b * tracked..(b + 1) * tracked].copy_from_slice(&self.known);
            }
        }

        std::mem::take(&mut self.flow)
    }

    /// Forget what the walk through the blocks has learned.
    fn reset(&mut self) {
        self.learned.fill(UNKNOWN);
        self.accessed.fill(0);
        self.heads.fill(0);
        self.nodes.clear();
        self.loaded_from.fill((0, 0));
        self.stored_at.fill(0);
        self.known.fill(UNKNOWN);
        self.clock = 0;
        self.barrier = 0;
        self.epoch = 1;
    }

    /// What `inst` does to the facts, as the backends report it while lowering.
    fn step(&mut self, inst: &Inst) {
        match inst {
            Inst::Load {
                dst,
                ty,
                addr,
            } => {
                self.check(*addr);
                self.load(*dst, *ty, *addr);
            }
            Inst::Store {
                ty,
                addr,
                value,
            } => {
                self.check(*addr);
                self.store(*ty, *addr, *value);
            }
            Inst::Copy {
                dst,
                src,
                size,
            } if *size > 0 => {
                self.check(*dst);
                self.check(*src);
            }
            Inst::Zero {
                dst,
                size,
            } if *size > 0 => {
                self.check(*dst);
            }
            _ => {}
        }
    }

    /// Start lowering `block`. `chained`: it is only entered from the block lowered just before
    /// it, so everything learned there still holds.
    pub fn enter_block(&mut self, block: BlockId, chained: bool) {
        self.block = block.0;

        if !self.enabled || chained {
            return;
        }

        self.epoch += 1;
        self.clock += 1;
        self.barrier = self.clock;

        let start = block.0 as usize * self.flow.tracked;

        self.known
            .copy_from_slice(&self.flow.entry[start..start + self.flow.tracked]);
    }

    /// `dst` is loaded (as `ty`) from `addr`.
    pub fn load(&mut self, dst: Val, ty: Ty, addr: Val) {
        if self.enabled
            && ty == Ty::Ptr
            && let Some(slot) = self.tracked_slot(addr)
        {
            self.clock += 1;
            self.loaded_from[dst.0 as usize] = (slot as u32 + 1, self.clock);
            self.learned[dst.0 as usize] = self.known[slot];
        }
    }

    /// `value` is stored (as `ty`) to `addr`.
    pub fn store(&mut self, ty: Ty, addr: Val, value: Val) {
        if self.enabled
            && let Some(slot) = self.tracked_slot(addr)
        {
            let known = if ty == Ty::Ptr {
                self.lower_bound(value)
            } else {
                UNKNOWN
            };

            self.clock += 1;
            self.stored_at[slot] = self.clock;
            self.known[slot] = known;
        }
    }

    /// Whether an access through `addr` needs a check: null checks are on and `addr` is not known
    /// to be outside the first page here. Past the access it is, and so is what the variable it
    /// came from holds, until the next store to that variable.
    pub fn check(&mut self, addr: Val) -> bool {
        if !self.enabled || self.fixed[addr.0 as usize] {
            return false;
        }

        let needed = self.lower_bound(addr) > 0;
        let (root, at) = self.root(addr);

        if self.accessed[root] == self.epoch {
            self.accessed_at[root] = self.accessed_at[root].min(at);
        } else {
            self.accessed[root] = self.epoch;
            self.accessed_at[root] = at;
        }

        let head = self.heads[root];

        if head != 0 && self.nodes[head as usize - 1].0 == self.block {
            let node = &mut self.nodes[head as usize - 1];

            node.1 = node.1.min(at);
        } else {
            self.nodes.push((self.block, at, head));
            self.heads[root] = self.nodes.len() as u32;
        }

        if let Some(slot) = self.loaded_slot(root) {
            self.known[slot] = self.known[slot].min(at);
        }

        needed
    }

    /// The tracked slot a direct load or store of `addr` reads or writes.
    fn tracked_slot(&self, addr: Val) -> Option<usize> {
        let slot = self.slot_addr.get(addr.0 as usize)?.checked_sub(1)? as usize;

        (self.track[slot] != 0).then(|| self.track[slot] as usize - 1)
    }

    /// The tracked slot `v` was loaded from, if it has not been stored to since.
    fn loaded_slot(&self, v: usize) -> Option<usize> {
        let (slot, time) = self.loaded_from[v];
        let slot = slot.checked_sub(1)? as usize;

        (time > self.barrier && time > self.stored_at[slot]).then_some(slot)
    }

    /// The smallest `k` for which `v + k` is known not to be in the first page here
    /// (`UNKNOWN` if there is none).
    fn lower_bound(&self, v: Val) -> u32 {
        if self.fixed[v.0 as usize] {
            return 0;
        }

        let (root, at) = self.root(v);
        let mut best = self.learned[root];

        if self.accessed[root] == self.epoch {
            best = best.min(self.accessed_at[root]);
        }

        let mut node = self.heads[root];

        while node != 0 && best > 0 {
            let (block, offset, next) = self.nodes[node as usize - 1];

            if block != self.block && self.flow.dominates(block, self.block) {
                best = best.min(offset);
            }

            node = next;
        }

        if let Some(slot) = self.loaded_slot(root) {
            best = best.min(self.known[slot]);
        }

        if best == UNKNOWN {
            UNKNOWN
        } else {
            best.saturating_sub(at)
        }
    }
}

/// Reachable blocks in reverse post-order, entry first.
fn reverse_post_order(func: &Func) -> Vec<usize> {
    let mut visited = vec![false; func.blocks.len()];
    let mut post = Vec::new();
    let mut stack = vec![(0usize, func.blocks[0].term.successors(), 0usize)];

    visited[0] = true;

    while let Some((block, next, at)) = stack.last_mut() {
        if let Some(&target) = next.get(*at) {
            *at += 1;

            let target = target.0 as usize;

            if !visited[target] {
                visited[target] = true;
                stack.push((target, func.blocks[target].term.successors(), 0));
            }
        } else {
            post.push(*block);
            stack.pop();
        }
    }

    post.reverse();
    post
}

/// Preorder numbers of the dominator tree: for each block its own, and the last one below it
/// (`u32::MAX` for an unreachable block). `order` is the reverse post-order.
fn dominator_tree(
    order: &[usize],
    preds: &[Vec<u32>],
    count: usize,
    acyclic: bool,
) -> (Vec<u32>, Vec<u32>) {
    let mut first = vec![u32::MAX; count];
    let mut last = vec![u32::MAX; count];

    if order.is_empty() {
        return (first, last);
    }

    let mut number = vec![usize::MAX; count];

    for (i, &b) in order.iter().enumerate() {
        number[b] = i;
    }

    // Cooper, Harvey and Kennedy: walk both fingers up until they meet.
    let mut idom = vec![usize::MAX; count];

    idom[order[0]] = order[0];

    let mut changed = true;

    for round in 0..=count {
        if !changed || (acyclic && round == 1) {
            break;
        }

        changed = false;

        for &b in order.iter().skip(1) {
            let mut new = usize::MAX;

            for &p in &preds[b] {
                let p = p as usize;

                if idom[p] == usize::MAX {
                    continue;
                }

                new = if new == usize::MAX {
                    p
                } else {
                    let (mut a, mut c) = (p, new);

                    for _ in 0..=count * 2 {
                        if a == c {
                            break;
                        }

                        if number[a] > number[c] {
                            a = idom[a];
                        } else {
                            c = idom[c];
                        }
                    }

                    a
                };
            }

            if idom[b] != new {
                idom[b] = new;
                changed = true;
            }
        }
    }

    let mut children: Vec<Vec<usize>> = vec![Vec::new(); count];

    for &b in order.iter().skip(1) {
        children[idom[b]].push(b);
    }

    let mut next = 1u32;
    let mut stack = vec![(order[0], 0usize)];

    first[order[0]] = 0;

    while let Some(&mut (block, ref mut at)) = stack.last_mut() {
        if let Some(&child) = children[block].get(*at) {
            *at += 1;
            first[child] = next;
            next += 1;
            stack.push((child, 0));
        } else {
            last[block] = next - 1;
            stack.pop();
        }
    }

    (first, last)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{Builder, Conv, Sig};

    fn sig() -> Sig {
        Sig {
            params: vec![Ty::Ptr, Ty::I8],
            returns: Vec::new(),
            conv: Conv::Jai,
            c_varargs: false,
            c_fixed: 0,
            c_abi: None,
        }
    }

    /// Stores the pointer parameter in a variable and loads it in two blocks after a branch;
    /// with `looped` the join jumps back to the branch.
    fn function(looped: bool) -> Func {
        let mut b = Builder::new("f".into(), sig());
        let (ptr, cond) = (b.param(0), b.param(1));
        let slot = b.slot(8, 8);
        let var = b.slot_addr(slot);

        b.store(Ty::Ptr, var, ptr);

        let head = b.new_block();
        let (left, right, join) = (b.new_block(), b.new_block(), b.new_block());

        b.jump(head);
        b.switch_to(head);
        b.branch(cond, left, right);

        for side in [left, right] {
            b.switch_to(side);

            let p = b.load(Ty::Ptr, var);

            b.load(Ty::I64, p);
            b.jump(join);
        }

        b.switch_to(join);

        if looped {
            b.jump(head);
        } else {
            b.ret(Vec::new());
        }

        let mut func = b.finish();

        func.null_checks = true;
        func
    }

    #[test]
    fn a_function_without_a_loop_is_analysed_in_one_pass() {
        let facts = NullChecks::new(&function(false));

        assert_eq!(facts.flow.tracked, 1);
        assert_eq!(facts.flow.rounds, 1);
    }

    #[test]
    fn a_loop_needs_a_pass_to_confirm_what_it_found() {
        let facts = NullChecks::new(&function(true));

        assert!(facts.flow.rounds >= 2);
    }
}
