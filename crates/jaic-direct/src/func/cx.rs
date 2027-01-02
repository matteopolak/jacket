//! The state the lowering of one function shares with its target: values, registers, frame.
use jaic::ir::{BlockId, Func, Inst, SlotId, Ty, Val};
use jaic_asm::Label;
use jaic_object::SymId;

use super::alloc::{Active, Allocator};
use super::analysis::{Analysis, Buffers, Facts, ValInfo};
use super::frame::Frame;
use crate::reg::{PReg, RegClass, RegInfo, RegSet};

/// An operand: a register, or an immediate the using instruction takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Src {
    Reg(PReg),
    Imm(i64),
}

/// What an address is relative to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AddrBase {
    Reg(PReg),
    Frame,
    Sym(SymId),
}

/// `base + index << shift + disp`. `Frame`: `disp` is from the frame pointer and already final.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Addr {
    pub base: AddrBase,
    pub index: Option<(PReg, u8)>,
    pub disp: i32,
}

/// The moves the allocator needs from a target, to spill, reload and shuffle.
pub trait Moves {
    fn mov(&mut self, ty: Ty, dst: PReg, src: PReg);
    fn load_const(&mut self, ty: Ty, dst: PReg, bits: u64);
    fn load_frame(&mut self, ty: Ty, dst: PReg, disp: i32);
    fn store_frame(&mut self, ty: Ty, disp: i32, src: PReg);
    fn lea(&mut self, dst: PReg, addr: &Addr);
}

/// Which immediates and address shapes the using instruction takes; the target answers. A
/// constant narrower than 64 bits is offered sign-extended from its width.
pub trait Fits {
    fn imm(&self, value: i64) -> bool;
    fn disp(&self, disp: i64) -> bool;
    fn index(&self) -> bool;
}

/// The state of one function being lowered, over the allocator `A` (tests also run the
/// reference allocator).
pub struct FuncCx<'f, A: Allocator<'f> = Active<'f>> {
    func: &'f Func,
    facts: Facts<'f>,
    pub(super) alloc: A,
    pub(super) frame: Frame,
    labels: Vec<Label>,
    sym: SymId,
    pos: u32,
    /// The code position of each `Inst::Loc` met: (position, index of the marker among them).
    lines: Vec<(u32, u32)>,
    /// Where the lists go back to when the function is done.
    bufs: &'f mut Buffers,
}

impl<'f, A: Allocator<'f>> Drop for FuncCx<'f, A> {
    fn drop(&mut self) {
        self.bufs.labels = std::mem::take(&mut self.labels);
        self.bufs.slots = self.frame.take_slots();
        self.bufs.lines = std::mem::take(&mut self.lines);
    }
}

impl<'f> FuncCx<'f, Active<'f>> {
    /// `v`'s register when it is in one now (see `Active::held`): the hot forms' query, which
    /// moves nothing.
    #[inline(always)]
    pub fn held(&mut self, v: Val) -> Option<PReg> {
        self.alloc.held(v)
    }
}

impl<'f, A: Allocator<'f>> FuncCx<'f, A> {
    /// The state for `func`, whose symbol is `sym`, with `labels` for its blocks. `analysis` has
    /// been run on `func`; it also lends the allocator its reusable memory.
    pub fn new(
        func: &'f Func,
        analysis: &'f mut Analysis,
        regs: &'static RegInfo,
        sym: SymId,
        labels: Vec<Label>,
    ) -> Self {
        let (facts, state, bufs) = analysis.split();
        let slots = std::mem::take(&mut bufs.slots);
        let mut lines = std::mem::take(&mut bufs.lines);

        lines.clear();

        FuncCx {
            func,
            facts,
            alloc: A::new(func, facts, state, regs),
            frame: Frame::new_in(func, slots),
            labels,
            sym,
            pos: 0,
            lines,
            bufs,
        }
    }

    pub fn func(&self) -> &'f Func {
        self.func
    }

    /// The function's symbol.
    pub fn sym(&self) -> SymId {
        self.sym
    }

    pub fn ty(&self, v: Val) -> Ty {
        self.func.vals[v.0 as usize]
    }

    /// What the analysis knows about `v`.
    pub fn info(&self, v: Val) -> &ValInfo {
        &self.facts.info[v.0 as usize]
    }

    /// The instruction that defines `v` (`None` for a parameter).
    pub fn def(&self, v: Val) -> Option<&'f Inst> {
        self.facts.def(self.func, v)
    }

    /// The position of the instruction being lowered (see `analysis`).
    pub fn pos(&self) -> u32 {
        self.pos
    }

    /// The `Inst::Loc` markers met so far: (code position, marker number).
    pub fn lines(&self) -> &[(u32, u32)] {
        &self.lines
    }

    pub(super) fn mark_line(&mut self, code_pos: u32) {
        let n = self.lines.len() as u32;

        self.lines.push((code_pos, n));
    }

    /// The code from `code_pos` on belongs to marker `n` again: code emitted apart from the
    /// instruction it belongs to.
    pub fn mark_line_again(&mut self, code_pos: u32, n: u32) {
        self.lines.push((code_pos, n));
    }

    /// `v` in a register of its class. It stays there until `end_inst`.
    pub fn use_reg(&mut self, m: &mut impl Moves, v: Val) -> PReg {
        let ty = self.ty(v);

        self.alloc.use_reg(m, &mut self.frame, ty, v)
    }

    /// `v` in exactly `r`; whatever was there is moved or spilled.
    pub fn use_reg_in(&mut self, m: &mut impl Moves, v: Val, r: PReg) {
        let ty = self.ty(v);

        self.alloc.use_reg_in(m, &mut self.frame, ty, v, r);
    }

    /// `v`'s value copied into `r`, a register the allocator never hands out (a scratch
    /// register); nothing is tracked, so `r` holds it only until the lowering changes `r`.
    pub fn copy_to(&mut self, m: &mut impl Moves, v: Val, r: PReg) {
        let ty = self.ty(v);

        self.alloc.copy_to(m, &mut self.frame, ty, v, r);
    }

    /// `v` as an immediate when it is a constant that `fits`, else as `use_reg`.
    pub fn use_src(&mut self, m: &mut impl Moves, v: Val, fits: &impl Fits) -> Src {
        let ty = self.ty(v);

        self.alloc.use_src(m, &mut self.frame, ty, v, fits)
    }

    /// The address `v` holds, folded as far as `fits` allows (frame, symbol, base plus
    /// displacement). Registers in it stay taken until `end_inst`.
    pub fn use_addr(&mut self, m: &mut impl Moves, v: Val, fits: &impl Fits) -> Addr {
        let ty = self.ty(v);

        self.alloc.use_addr(m, &mut self.frame, ty, v, fits)
    }

    /// A register for the result `v`.
    pub fn def_reg(&mut self, m: &mut impl Moves, v: Val) -> PReg {
        let ty = self.ty(v);

        self.alloc.def_reg(m, &mut self.frame, ty, v)
    }

    /// A register that holds `operand`'s value now and is `v`'s from here on: `operand`'s own
    /// when it dies at this instruction, else a copy. For two-address instructions; call it after
    /// the instruction's other uses.
    pub fn def_reuse(&mut self, m: &mut impl Moves, v: Val, operand: Val) -> PReg {
        let ty = self.ty(v);
        let op = self.ty(operand);

        self.alloc.def_reuse(m, &mut self.frame, ty, v, op, operand)
    }

    /// `v` is in `r` after this instruction (a call's result, `rax` after a division).
    pub fn def_in(&mut self, m: &mut impl Moves, v: Val, r: PReg) {
        let ty = self.ty(v);

        self.alloc.def_in(m, &mut self.frame, ty, v, r);
    }

    /// Frees `set`: values in them that are still needed go to their homes.
    pub fn clobber(&mut self, m: &mut impl Moves, set: RegSet) {
        self.alloc.clobber(m, &mut self.frame, set);
    }

    /// `size` bytes of the frame aligned to `align` (at most 16), for this function's whole run.
    pub fn frame_area(&mut self, size: u32, align: u32) -> Addr {
        Addr {
            base: AddrBase::Frame,
            index: None,
            disp: self.frame.alloc(size, align),
        }
    }

    /// `r` is this instruction's own until `end_inst`, for a value with no IR name (a piece of a
    /// by-value argument); whatever was there is moved or spilled first.
    pub fn take_reg(&mut self, m: &mut impl Moves, r: PReg) {
        self.alloc.take_reg(m, &mut self.frame, r);
    }

    /// A register free until `end_inst`, beyond the two reserved scratch registers.
    pub fn temp(&mut self, m: &mut impl Moves, class: RegClass) -> PReg {
        self.alloc.temp(m, &mut self.frame, class)
    }

    /// After a call: frees the registers its operands used.
    pub fn release_operands(&mut self) {
        self.alloc.release_operands();
    }

    /// Releases this instruction's registers and frees values whose last use it was.
    #[inline(always)]
    pub fn end_inst(&mut self, m: &mut impl Moves) {
        self.alloc.end_inst(m, &mut self.frame);
        self.pos += 1;
    }

    /// Whether `v`'s definition is absorbed by its uses, so the target emits nothing for it.
    pub fn is_lazy(&self, v: Val) -> bool {
        self.alloc.is_lazy(v)
    }

    /// The definition of a lazy `v`, for the target to absorb where it is used: the `Cmp` a
    /// `Branch` tests, for one.
    pub fn lazy_def(&self, v: Val) -> Option<&'f Inst> {
        self.alloc.lazy_def(v)
    }

    /// The plan of `sig`: from this unit's few recent ones, else from `env`'s table.
    pub fn plan(
        &mut self,
        env: &super::lower::Env<'_>,
        sig: &jaic::ir::Sig,
    ) -> std::sync::Arc<crate::abi::CallPlan> {
        const RECENT: usize = 8;

        let plans = &mut self.bufs.plans;

        if let Some(at) = plans.iter().position(|(s, _)| s == sig) {
            let hit = plans[at].1.clone();

            plans[..=at].rotate_right(1);

            return hit;
        }

        let plan = env.plan(sig);

        if plans.len() == RECENT {
            plans.pop();
        }

        plans.insert(0, (sig.clone(), plan.clone()));
        plan
    }

    /// The address of stack slot `slot`.
    pub fn slot(&self, slot: SlotId) -> Addr {
        Addr {
            base: AddrBase::Frame,
            index: None,
            disp: self.frame.slot(slot),
        }
    }

    /// The offset from the frame pointer of the first byte of `slot`.
    pub fn frame_offset(&self, slot: SlotId) -> i32 {
        self.frame.slot(slot)
    }

    /// The home of a value that must be in memory.
    pub fn home(&mut self, v: Val) -> i32 {
        self.alloc.home(&mut self.frame, v)
    }

    pub fn block_label(&self, block: BlockId) -> Label {
        self.labels[block.0 as usize]
    }
}
