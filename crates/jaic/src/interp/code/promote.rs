//! Locals in registers.
//!
//! The IR keeps every local in a stack slot, so `i += 1` is a load, an add and a store, and a
//! parameter is stored into its slot before anything reads it. A slot whose address is never
//! taken (no `FrameAddr` op names it) is only reached by the frame loads and stores `build`
//! made, and can live in registers instead: each distinct (offset, size) piece of such a slot
//! becomes a register of its own. That turns the loads and stores into register moves, and
//! the moves are mostly removed again:
//!
//! - a parameter stored once at entry is the parameter itself;
//! - `t = op ...; r = t` writes `r` directly;
//! - `t = r; ... t ...` reads `r` directly, as long as `r` is not written in between.
//!
//! The IR instructions an `Op::Ir` runs name IR values, so a value one of them reads or writes
//! cannot be renamed; the forwarding only applies to values all of whose readers are ops.
use super::{CodeBlock, Op};
use crate::fxhash::HashMap;
use crate::ir::{self, Inst, Term, Ty};
use crate::layout::DataLayout;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Use {
    Read,
    Write,
}

/// The registers of a call's list in `pool`: after its location come its arguments, then its
/// results.
fn visit_call(
    at: u32,
    nargs: u16,
    nrets: u16,
    pool: &mut [u32],
    f: &mut impl FnMut(Use, &mut u32),
) {
    use Use::{Read, Write};

    let (at, nargs, nrets) = (at as usize + 1, nargs as usize, nrets as usize);

    for r in &mut pool[at..at + nargs] {
        f(Read, r);
    }

    for r in &mut pool[at + nargs..at + nargs + nrets] {
        f(Write, r);
    }
}

/// Calls `f` for each register `op` reads and writes, reads first.
#[expect(
    clippy::too_many_lines,
    reason = "one arm per op, each naming the registers it reads and writes"
)]
pub(super) fn visit(op: &mut Op, pool: &mut [u32], f: &mut impl FnMut(Use, &mut u32)) {
    use Use::{Read, Write};

    match op {
        Op::Const {
            dst, ..
        }
        | Op::FrameAddr {
            dst, ..
        }
        | Op::GlobalAddr {
            dst, ..
        }
        | Op::ForeignAddr {
            dst, ..
        }
        | Op::ProcAddr {
            dst, ..
        }
        | Op::LoadFrame {
            dst, ..
        }
        | Op::LoadFrame8 {
            dst, ..
        }
        | Op::LoadFrame32 {
            dst, ..
        }
        | Op::LoadFrame64 {
            dst, ..
        } => f(Write, dst),
        Op::Add {
            dst,
            a,
            b,
        }
        | Op::AddScaled {
            dst,
            a,
            b,
            ..
        }
        | Op::Sub {
            dst,
            a,
            b,
        }
        | Op::Mul {
            dst,
            a,
            b,
        }
        | Op::Bin {
            dst,
            a,
            b,
            ..
        }
        | Op::Div {
            dst,
            a,
            b,
            ..
        }
        | Op::Cmp {
            dst,
            a,
            b,
            ..
        } => {
            f(Read, a);
            f(Read, b);
            f(Write, dst);
        }
        Op::AddImm {
            dst,
            a,
            ..
        }
        | Op::MulImm {
            dst,
            a,
            ..
        }
        | Op::BinImm {
            dst,
            a,
            ..
        }
        | Op::DivImm {
            dst,
            a,
            ..
        }
        | Op::SDivImm {
            dst,
            a,
            ..
        }
        | Op::SRemImm {
            dst,
            a,
            ..
        }
        | Op::UDivImm {
            dst,
            a,
            ..
        }
        | Op::URemImm {
            dst,
            a,
            ..
        }
        | Op::CmpImm {
            dst,
            a,
            ..
        }
        | Op::Un {
            dst,
            a,
            ..
        } => {
            f(Read, a);
            f(Write, dst);
        }
        Op::Conv {
            dst,
            src,
            ..
        }
        | Op::Mov {
            dst,
            src,
        }
        | Op::Ext {
            dst,
            src,
            ..
        } => {
            f(Read, src);
            f(Write, dst);
        }
        Op::Load {
            dst,
            base,
            ..
        }
        | Op::Load8 {
            dst,
            base,
            ..
        }
        | Op::Load32 {
            dst,
            base,
            ..
        }
        | Op::Load64 {
            dst,
            base,
            ..
        } => {
            f(Read, base);
            f(Write, dst);
        }
        Op::Store {
            base,
            value,
            ..
        }
        | Op::Store8 {
            base,
            value,
            ..
        }
        | Op::Store32 {
            base,
            value,
            ..
        }
        | Op::Store64 {
            base,
            value,
            ..
        } => {
            f(Read, base);
            f(Read, value);
        }
        Op::StoreFrame {
            value, ..
        }
        | Op::StoreFrame8 {
            value, ..
        }
        | Op::StoreFrame32 {
            value, ..
        }
        | Op::StoreFrame64 {
            value, ..
        } => f(Read, value),
        Op::StoreImm {
            base, ..
        } => f(Read, base),
        Op::Copy {
            dst,
            src,
            ..
        } => {
            f(Read, dst);
            f(Read, src);
        }
        Op::Zero {
            dst, ..
        } => f(Read, dst),
        Op::MemCopy {
            dst,
            src,
            len,
        }
        | Op::MemSet {
            dst,
            value: src,
            len,
        } => {
            f(Read, dst);
            f(Read, src);
            f(Read, len);
        }
        Op::Call {
            at,
            nargs,
            nrets,
            ..
        } => visit_call(*at, *nargs, *nrets, pool, f),
        Op::CallPointer {
            target,
            at,
            nargs,
            nrets,
        } => {
            f(Read, target);
            visit_call(*at, *nargs, *nrets, pool, f);
        }
        Op::WideInt {
            has_result,
            nargs,
            at,
            ..
        } => {
            let (at, nargs) = (*at as usize, *nargs as usize);

            for r in &mut pool[at..at + nargs] {
                f(Read, r);
            }

            if *has_result {
                f(Write, &mut pool[at + nargs]);
            }
        }
        Op::BoundsCheck {
            index,
            count,
        } => {
            f(Read, index);
            f(Read, count);
        }
        Op::Branch {
            cond, ..
        } => f(Read, cond),
        Op::BranchCmp {
            a,
            b,
            ..
        } => {
            f(Read, a);
            f(Read, b);
        }
        Op::BranchCmpImm {
            a, ..
        }
        | Op::BranchTest {
            a, ..
        } => f(Read, a),
        Op::Ret1 {
            src,
        } => f(Read, src),
        Op::RetN {
            at,
            n,
        } => {
            for r in &mut pool[*at as usize..(*at + *n) as usize] {
                f(Read, r);
            }
        }
        Op::StoreFrameImm {
            ..
        }
        | Op::Loc {
            ..
        }
        | Op::Line {
            ..
        }
        | Op::Ir {
            ..
        }
        | Op::Jump {
            ..
        }
        | Op::Ret0
        | Op::Term {
            ..
        } => {}
        Op::BoundsThenAddScaled {
            ..
        }
        | Op::LoadFrame64ThenAddScaled {
            ..
        }
        | Op::Load64ThenLoad64 {
            ..
        }
        | Op::AddScaledThenLoad8 {
            ..
        }
        | Op::BoundsThenLoadFrame64 {
            ..
        }
        | Op::LoadFrame64ThenBounds {
            ..
        }
        | Op::AddImmThenAddImm {
            ..
        } => unreachable!("`fuse` runs after the registers are chosen"),
    }
}

/// Whether an op with no effect besides writing its register (so it can go when nobody reads it).
fn pure(op: &Op) -> bool {
    matches!(
        op,
        Op::Const { .. }
            | Op::Mov { .. }
            | Op::Ext { .. }
            | Op::FrameAddr { .. }
            | Op::Add { .. }
            | Op::AddScaled { .. }
            | Op::GlobalAddr { .. }
            | Op::ProcAddr { .. }
            | Op::AddImm { .. }
            | Op::Sub { .. }
            | Op::Mul { .. }
            | Op::MulImm { .. }
            | Op::SDivImm { .. }
            | Op::SRemImm { .. }
            | Op::UDivImm { .. }
            | Op::URemImm { .. }
            | Op::Cmp { .. }
            | Op::CmpImm { .. }
            | Op::Bin { .. }
            | Op::BinImm { .. }
            | Op::Un { .. }
            | Op::Conv { .. }
    )
}

/// Whether `op`, which writes `reg`, leaves a value that `mask` keeps whole: it is the width of
/// its type, or one bit for a comparison. (Registers hold values masked to their type.)
fn fits(op: &Op, reg: u32, mask: u32, layout: &DataLayout) -> bool {
    let within = |bits: u64| bits & !(mask as u64) == 0;
    let bytes = |n: u64| {
        if n >= 8 {
            u64::MAX
        } else {
            (1u64 << (n * 8)) - 1
        }
    };

    match *op {
        Op::Cmp {
            dst, ..
        }
        | Op::CmpImm {
            dst, ..
        } => dst == reg && within(1),
        Op::Bin {
            dst,
            ty,
            ..
        }
        | Op::BinImm {
            dst,
            ty,
            ..
        } => dst == reg && within(bytes(ty.size(layout))),
        Op::Load {
            dst,
            ty,
            ..
        }
        | Op::LoadFrame {
            dst,
            ty,
            ..
        } => dst == reg && within(bytes(ty.size(layout))),
        Op::Load8 {
            dst, ..
        }
        | Op::LoadFrame8 {
            dst, ..
        } => dst == reg && within(0xff),
        Op::Load32 {
            dst, ..
        }
        | Op::LoadFrame32 {
            dst, ..
        } => dst == reg && within(0xffff_ffff),
        Op::Ext {
            dst,
            mask: inner,
            ..
        } => dst == reg && within(inner as u64),
        _ => false,
    }
}

/// How many edges reach each block of `func`; the entry block's count includes the call.
fn predecessors(func: &ir::Func) -> Vec<u32> {
    let mut preds = vec![0; func.blocks.len()];

    if let Some(entry) = preds.first_mut() {
        *entry = 1;
    }

    for block in &func.blocks {
        for next in block.term.successor_ids() {
            preds[next.0 as usize] += 1;
        }
    }

    preds
}

/// The registers an IR instruction run by `Op::Ir` reads and writes.
pub(super) fn ir_regs(func: &ir::Func, op: &Op, reads: &mut Vec<u32>, writes: &mut Vec<u32>) {
    match *op {
        Op::Ir {
            block,
            inst,
            ..
        } => super::inst_vals(
            &func.blocks[block as usize].insts[inst as usize],
            &mut |v| writes.push(v.0),
            &mut |v| reads.push(v.0),
        ),
        Op::Term {
            block,
        } => {
            if let Term::Switch {
                value, ..
            } = &func.blocks[block as usize].term
            {
                reads.push(value.0);
            }
        }
        _ => {}
    }
}

/// How many ops past a move `forward_copies` looks for readers.
const WINDOW: usize = 64;

struct Pass<'a> {
    func: &'a ir::Func,
    ops: &'a mut Vec<Op>,
    pool: &'a mut Vec<u32>,
    blocks: &'a mut [CodeBlock],
    layout: &'a DataLayout,
    /// IR definitions of each value.
    defs: &'a [u32],
    /// Registers below this are IR values; the rest are slot pieces.
    base: u32,
    dead: Vec<bool>,
    /// How many edges reach each block (the entry block counts the call as one).
    preds: Vec<u32>,
    /// Reads of each register by any live op (the ones an `Op::Ir` makes included).
    reads: Vec<u32>,
    writes: Vec<u32>,
}

/// Move the scalar locals of `ops` (the ops of `blocks`, endings not yet resolved to op
/// indices) into registers, and tidy up after. Returns the number of registers now needed.
pub(super) fn promote(
    func: &ir::Func,
    (offsets, keep): (&[u64], &[bool]),
    defs: &[u32],
    ops: &mut Vec<Op>,
    pool: &mut Vec<u32>,
    blocks: &mut Vec<CodeBlock>,
    layout: &DataLayout,
) -> usize {
    let base = func.vals.len() as u32;
    let Some(pieces) = pieces(func, offsets, keep, ops, layout) else {
        return base as usize;
    };
    // The pieces' registers, in the order of their offsets.
    let mut order: Vec<(u64, (u8, u32))> = pieces.into_iter().collect();

    order.sort_by_key(|(off, _)| *off);
    let mut reg_of = HashMap::default();

    for (i, (off, (size, _))) in order.iter().enumerate() {
        reg_of.insert(*off, (base + i as u32, *size));
    }

    let nregs = base as usize + order.len();

    for op in ops.iter_mut() {
        *op = match *op {
            Op::LoadFrame {
                dst,
                off,
                ..
            } => match reg_of.get(&(off as u64)) {
                Some(&(r, _)) => Op::Mov {
                    dst,
                    src: r,
                },
                None => *op,
            },
            Op::StoreFrame {
                off,
                value,
                ..
            } => match reg_of.get(&(off as u64)) {
                Some(&(r, size)) => store_to(r, size, value),
                None => *op,
            },
            Op::StoreFrameImm {
                ty,
                off,
                imm,
            } => match reg_of.get(&(off as u64)) {
                Some(&(r, _)) => Op::Const {
                    dst: r,
                    value: super::mask(ty, imm as i64 as u64),
                },
                None => *op,
            },
            other => other,
        };
    }

    let mut pass = Pass {
        func,
        ops,
        pool,
        blocks,
        layout,
        defs,
        base,
        dead: Vec::new(),
        preds: predecessors(func),
        reads: vec![0; nregs],
        writes: vec![0; nregs],
    };

    pass.run();
    nregs
}

/// `r = value` for a piece of `size` bytes: what a store of that width leaves there.
fn store_to(r: u32, size: u8, value: u32) -> Op {
    if size == 8 {
        Op::Mov {
            dst: r,
            src: value,
        }
    } else {
        Op::Ext {
            dst: r,
            src: value,
            mask: ((1u64 << (size as u32 * 8)) - 1) as u32,
        }
    }
}

/// The (frame offset -> size, slot) pieces of the slots that can live in registers; `None`
/// when there are none.
fn pieces(
    func: &ir::Func,
    offsets: &[u64],
    keep: &[bool],
    ops: &[Op],
    layout: &DataLayout,
) -> Option<HashMap<u64, (u8, u32)>> {
    let slot_of = |off: u64| offsets.partition_point(|&o| o <= off).checked_sub(1);
    // Slots whose address is taken, or that are reached any other way than by frame ops.
    let mut bad: Vec<bool> = (0..func.slots.len())
        .map(|s| keep.get(s).copied().unwrap_or(false))
        .collect();
    let mut accesses: Vec<Vec<(u64, u8)>> = vec![Vec::new(); func.slots.len()];

    for op in ops {
        let (off, ty) = match *op {
            Op::FrameAddr {
                off, ..
            } => {
                // An address at the end of a slot, one past its last byte, is still that
                // slot's (`*x + 1`, stepped back), besides being where the next one starts.
                for s in (0..offsets.partition_point(|&o| o <= off)).rev() {
                    if offsets[s] + func.slots[s].size < off {
                        break;
                    }

                    bad[s] = true;

                    if offsets[s] < off {
                        break;
                    }
                }

                continue;
            }
            Op::Ir {
                block,
                inst,
                ..
            } => {
                if let Inst::SlotAddr {
                    slot, ..
                } = &func.blocks[block as usize].insts[inst as usize]
                {
                    bad[slot.0 as usize] = true;
                }

                continue;
            }
            Op::LoadFrame {
                ty,
                off,
                ..
            }
            | Op::StoreFrame {
                ty,
                off,
                ..
            }
            | Op::StoreFrameImm {
                ty,
                off,
                ..
            } => (off as u64, ty),
            _ => continue,
        };
        let Some(s) = slot_of(off) else {
            continue;
        };
        let size = ty.size(layout);
        let end = offsets[s] + func.slots[s].size;

        if !matches!(
            ty,
            Ty::I8 | Ty::I16 | Ty::I32 | Ty::F32 | Ty::I64 | Ty::F64 | Ty::Ptr
        ) || off + size > end
        {
            bad[s] = true;
            continue;
        }

        accesses[s].push((off, size as u8));
    }

    let mut pieces = HashMap::default();

    for (s, list) in accesses.iter_mut().enumerate() {
        if bad[s] || list.is_empty() {
            continue;
        }

        list.sort_unstable();
        list.dedup();
        // Every access to an offset has one size, and none overlaps another.
        let overlaps = list.windows(2).any(|w| w[0].0 + w[0].1 as u64 > w[1].0);

        if overlaps {
            continue;
        }

        for &(off, size) in list.iter() {
            pieces.insert(off, (size, s as u32));
        }
    }

    (!pieces.is_empty()).then_some(pieces)
}

impl Pass<'_> {
    fn run(&mut self) {
        self.dead = vec![false; self.ops.len()];
        self.count();
        self.alias_entry_stores();
        self.relax_exts();

        for _ in 0..2 {
            for b in 0..self.blocks.len() {
                self.forward_stores(b);
                self.forward_copies(b);
            }

            self.drop_unread();
        }

        self.compact();
    }

    /// Count the reads and writes of each register by the live ops.
    fn count(&mut self) {
        self.reads.iter_mut().for_each(|n| *n = 0);
        self.writes.iter_mut().for_each(|n| *n = 0);
        let (mut reads, mut writes) = (Vec::new(), Vec::new());

        for i in 0..self.ops.len() {
            if self.dead[i] {
                continue;
            }

            let (r, w) = (&mut self.reads, &mut self.writes);

            visit(&mut self.ops[i], self.pool, &mut |u, reg| match u {
                Use::Read => r[*reg as usize] += 1,
                Use::Write => w[*reg as usize] += 1,
            });
            reads.clear();
            writes.clear();
            ir_regs(self.func, &self.ops[i], &mut reads, &mut writes);

            for &reg in &reads {
                self.reads[reg as usize] += 1;
            }

            for &reg in &writes {
                self.writes[reg as usize] += 1;
            }
        }
    }

    /// Whether an `Op::Ir` or `Op::Term` at `i` reads or writes `reg`.
    fn opaque(&self, i: usize, reg: u32) -> bool {
        if !matches!(self.ops[i], Op::Ir { .. } | Op::Term { .. }) {
            return false;
        }

        let (mut reads, mut writes) = (Vec::new(), Vec::new());

        ir_regs(self.func, &self.ops[i], &mut reads, &mut writes);
        reads.contains(&reg) || writes.contains(&reg)
    }

    /// Whether op `i` reads `reg`, and whether it writes it.
    fn touches(&mut self, i: usize, reg: u32) -> (bool, bool) {
        let (mut read, mut write) = (false, false);

        visit(&mut self.ops[i], self.pool, &mut |u, r| {
            if *r == reg {
                match u {
                    Use::Read => read = true,
                    Use::Write => write = true,
                }
            }
        });
        (read, write)
    }

    /// An `Ext` whose operand an earlier op of its block just computed within the mask is a move
    /// (a comparison stored to a `bool`, an `s32` operation stored to an `s32` local), which the
    /// passes below can then fold into the op that computes it.
    fn relax_exts(&mut self) {
        for b in 0..self.blocks.len() {
            let (start, end) = (self.blocks[b].start as usize, self.blocks[b].end as usize);

            for i in start..end {
                let Op::Ext {
                    dst,
                    src,
                    mask,
                } = self.ops[i]
                else {
                    continue;
                };

                if self.dead[i] {
                    continue;
                }

                for j in (start..i).rev() {
                    if self.dead[j] {
                        continue;
                    }

                    if self.opaque(j, src) {
                        break;
                    }

                    let (_, write) = self.touches(j, src);

                    if write {
                        if fits(&self.ops[j], src, mask, self.layout) {
                            self.ops[i] = Op::Mov {
                                dst,
                                src,
                            };
                        }

                        break;
                    }
                }
            }
        }
    }

    /// `piece = t` in the entry block, where nothing else ever writes the piece and `t` is
    /// written once and before: every read of the piece reads `t`.
    fn alias_entry_stores(&mut self) {
        if self.blocks.is_empty() || self.entered_again() {
            return;
        }

        let params = self.func.sig.params.len() as u32;
        let (start, end) = (self.blocks[0].start as usize, self.blocks[0].end as usize);

        for i in start..end {
            let Op::Mov {
                dst,
                src,
            } = self.ops[i]
            else {
                continue;
            };

            if dst < self.base
                || src >= self.base
                || self.writes[dst as usize] != 1
                || self.defs[src as usize] != 1
                || self.writes[src as usize] > 1
            {
                continue;
            }

            // `src` is a parameter, or an earlier result of the entry block.
            let mut defined = src < params;

            for j in start..i {
                defined |= !self.dead[j] && self.touches(j, src).1;
            }

            if !defined {
                continue;
            }

            for j in 0..self.ops.len() {
                if self.dead[j] {
                    continue;
                }

                visit(&mut self.ops[j], self.pool, &mut |u, r| {
                    if u == Use::Read && *r == dst {
                        *r = src;
                    }
                });
            }

            self.reads[src as usize] += self.reads[dst as usize];
            self.reads[dst as usize] = 0;
            self.dead[i] = true;
            self.reads[src as usize] -= 1;
        }
    }

    /// Whether a jump goes to the entry block, which then may run more than once.
    fn entered_again(&self) -> bool {
        self.ops.iter().enumerate().any(|(i, op)| {
            !self.dead[i]
                && matches!(
                    op,
                    Op::Jump {
                        target: 0
                    } | Op::Branch {
                        target: 0,
                        ..
                    } | Op::BranchCmp {
                        target: 0,
                        ..
                    } | Op::BranchCmpImm {
                        target: 0,
                        ..
                    } | Op::BranchTest {
                        target: 0,
                        ..
                    }
                )
        }) || self.func.blocks.iter().any(|b| match &b.term {
            Term::Switch {
                cases,
                default,
                ..
            } => default.0 == 0 || cases.iter().any(|(_, t)| t.0 == 0),
            _ => false,
        })
    }

    /// `t = op ...; piece = t` becomes `piece = op ...` when `t` has no other reader.
    fn forward_stores(&mut self, b: usize) {
        let (start, end) = (self.blocks[b].start as usize, self.blocks[b].end as usize);

        for i in start..end {
            let Op::Mov {
                dst,
                src,
            } = self.ops[i]
            else {
                continue;
            };

            if self.dead[i]
                || dst < self.base
                || src >= self.base
                || self.defs[src as usize] != 1
                || self.reads[src as usize] != 1
                || self.writes[src as usize] != 1
            {
                continue;
            }

            // The op before this one in the block that writes `src`; nothing in between may
            // touch the piece, since it would now be written earlier.
            let mut def = None;

            for j in (start..i).rev() {
                if self.dead[j] {
                    continue;
                }

                if self.opaque(j, src) {
                    break;
                }

                let (read, write) = self.touches(j, src);

                if read {
                    break;
                }

                let (reads_piece, writes_piece) = self.touches(j, dst);

                if write {
                    if !writes_piece {
                        def = Some(j);
                    }

                    break;
                }

                if reads_piece || writes_piece {
                    break;
                }
            }

            let Some(j) = def else {
                continue;
            };

            visit(&mut self.ops[j], self.pool, &mut |u, r| {
                if u == Use::Write && *r == src {
                    *r = dst;
                }
            });
            self.writes[src as usize] = 0;
            self.reads[src as usize] = 0;
            self.dead[i] = true;
        }
    }

    /// After `dst = src`, the ops that follow in the block read `src` where they read `dst`,
    /// until either is written. When neither is written by the end of the block, the same goes
    /// on in each successor only this block jumps to (a loop's step after its exit test).
    /// (The move goes when nothing reads `dst` any more.)
    fn forward_copies(&mut self, b: usize) {
        let (start, end) = (self.blocks[b].start as usize, self.blocks[b].end as usize);

        for i in start..end {
            let Op::Mov {
                dst,
                src,
            } = self.ops[i]
            else {
                continue;
            };

            if self.dead[i] || dst == src {
                continue;
            }

            if self.forward_copy(dst, src, i + 1, end) || self.reads[dst as usize] == 0 {
                continue;
            }

            for next in self.func.blocks[b].term.successor_ids() {
                let next = next.0 as usize;

                if next != b && self.preds[next] == 1 {
                    let (from, to) = (
                        self.blocks[next].start as usize,
                        self.blocks[next].end as usize,
                    );

                    self.forward_copy(dst, src, from, to);
                }
            }
        }
    }

    /// Reads of `dst` in ops `from..to` read `src` instead, up to the first op that writes
    /// either (or `WINDOW` ops). Whether the scan stopped early.
    fn forward_copy(&mut self, dst: u32, src: u32, from: usize, to: usize) -> bool {
        for j in (from..to).take(WINDOW) {
            if self.dead[j] {
                continue;
            }

            let mut moved = 0;

            visit(&mut self.ops[j], self.pool, &mut |u, r| {
                if u == Use::Read && *r == dst {
                    *r = src;
                    moved += 1;
                }
            });
            self.reads[src as usize] += moved;
            self.reads[dst as usize] -= moved;
            let (_, writes_dst) = self.touches(j, dst);
            let (_, writes_src) = self.touches(j, src);

            if writes_dst || writes_src || self.writes_opaque(j, dst, src) {
                return true;
            }
        }

        to - from > WINDOW
    }

    /// Whether an `Op::Ir` at `i` writes `a` or `b`.
    fn writes_opaque(&self, i: usize, a: u32, b: u32) -> bool {
        if !matches!(self.ops[i], Op::Ir { .. } | Op::Term { .. }) {
            return false;
        }

        let (mut reads, mut writes) = (Vec::new(), Vec::new());

        ir_regs(self.func, &self.ops[i], &mut reads, &mut writes);
        writes.contains(&a) || writes.contains(&b)
    }

    /// Remove effect-free ops whose result nothing needs. A register is needed when an op with
    /// an effect reads it, or when the pure op writing a needed register reads it, so a
    /// register only its own updates read (a loop counter nothing looks at) goes too.
    fn drop_unread(&mut self) {
        let mut needed = vec![false; self.reads.len()];
        let mut work = Vec::new();

        // The live pure ops writing each register: `first[reg]`, then `next[op]` (`NONE` ends).
        const NONE: u32 = u32::MAX;
        let mut first = vec![NONE; self.reads.len()];
        let mut next = vec![NONE; self.ops.len()];
        let (mut reads, mut writes) = (Vec::new(), Vec::new());

        for i in 0..self.ops.len() {
            if self.dead[i] {
                continue;
            }

            if pure(&self.ops[i]) {
                visit(&mut self.ops[i], self.pool, &mut |u, r| {
                    if u == Use::Write {
                        next[i] = first[*r as usize];
                        first[*r as usize] = i as u32;
                    }
                });
                continue;
            }

            reads.clear();
            writes.clear();
            ir_regs(self.func, &self.ops[i], &mut reads, &mut writes);
            visit(&mut self.ops[i], self.pool, &mut |u, r| {
                if u == Use::Read {
                    reads.push(*r);
                }
            });

            for &r in &reads {
                if !needed[r as usize] {
                    needed[r as usize] = true;
                    work.push(r);
                }
            }
        }

        while let Some(reg) = work.pop() {
            let mut i = first[reg as usize];

            while i != NONE {
                visit(&mut self.ops[i as usize], self.pool, &mut |u, r| {
                    if u == Use::Read && !needed[*r as usize] {
                        needed[*r as usize] = true;
                        work.push(*r);
                    }
                });
                i = next[i as usize];
            }
        }

        let mut changed = false;

        for (reg, &head) in first.iter().enumerate() {
            if needed[reg] {
                continue;
            }

            let mut i = head;

            while i != NONE {
                self.dead[i as usize] = true;
                changed = true;
                i = next[i as usize];
            }
        }

        if changed {
            self.count();
        }
    }

    /// Remove the dead ops and fix the block ranges.
    fn compact(&mut self) {
        let mut kept = Vec::with_capacity(self.ops.len());

        for block in self.blocks.iter_mut() {
            let (start, end) = (block.start as usize, block.end as usize);

            block.start = kept.len() as u32;
            kept.extend((start..end).filter(|&i| !self.dead[i]).map(|i| self.ops[i]));
            block.end = kept.len() as u32;
        }

        *self.ops = kept;
    }
}
