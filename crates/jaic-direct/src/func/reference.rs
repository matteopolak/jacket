//! The reference allocator: slow and obviously correct.
//!
//! Every value has an 8-byte home in the frame. A use loads the home into the next free register
//! of the class; a definition takes a free register and stores it to the home at `end_inst`.
//! Nothing lives in a register from one instruction to the next and nothing is lazy. It stays in
//! the tree as the comparison for the real allocator's tests.
use jaic::ir::{Func, Ty, Val};

use super::alloc::{Allocator, State};
use super::analysis::Facts;
use super::cx::Moves;
use super::frame::Frame;
use crate::reg::{PReg, RegClass, RegInfo, RegSet};

/// The reference allocator's state for one function.
pub struct Reference {
    regs: &'static RegInfo,
    /// Frame offset of each value's home; 0 until it is needed.
    homes: Vec<i32>,
    /// Registers taken by the instruction being lowered.
    busy: RegSet,
    /// Results to store to their homes at `end_inst`.
    pending: Vec<(Val, Ty, PReg)>,
}

impl Reference {
    fn free(&mut self, class: RegClass) -> PReg {
        let r = self.regs.allocatable[class.index()]
            .iter()
            .copied()
            .find(|&r| !self.busy.contains(r))
            .expect("an instruction needs more registers than the target has");

        self.busy.insert(r);
        r
    }
}

impl<'f> Allocator<'f> for Reference {
    fn new(func: &'f Func, _: Facts<'f>, _: &'f mut State, regs: &'static RegInfo) -> Self {
        Reference {
            regs,
            homes: vec![0; func.vals.len()],
            busy: RegSet::EMPTY,
            pending: Vec::new(),
        }
    }

    /// The home of `v`, made on first use.
    fn home(&mut self, frame: &mut Frame, v: Val) -> i32 {
        let h = &mut self.homes[v.0 as usize];

        if *h == 0 {
            *h = frame.alloc_home();
        }

        *h
    }

    fn use_reg(&mut self, m: &mut impl Moves, frame: &mut Frame, ty: Ty, v: Val) -> PReg {
        let r = self.free(RegClass::of(ty));
        let home = self.home(frame, v);

        m.load_frame(ty, r, home);
        r
    }

    fn use_reg_in(&mut self, m: &mut impl Moves, frame: &mut Frame, ty: Ty, v: Val, r: PReg) {
        let home = self.home(frame, v);

        self.busy.insert(r);
        m.load_frame(ty, r, home);
    }

    /// Puts `v` in `r`, a register the allocator never hands out, and tracks nothing.
    fn copy_to(&mut self, m: &mut impl Moves, frame: &mut Frame, ty: Ty, v: Val, r: PReg) {
        let home = self.home(frame, v);

        m.load_frame(ty, r, home);
    }

    fn def_reg(&mut self, _m: &mut impl Moves, _frame: &mut Frame, ty: Ty, v: Val) -> PReg {
        let r = self.free(RegClass::of(ty));

        self.pending.push((v, ty, r));
        r
    }

    fn def_reuse(
        &mut self,
        m: &mut impl Moves,
        frame: &mut Frame,
        ty: Ty,
        v: Val,
        operand_ty: Ty,
        operand: Val,
    ) -> PReg {
        let from = self.use_reg(m, frame, operand_ty, operand);
        let r = self.def_reg(m, frame, ty, v);

        m.mov(ty, r, from);
        r
    }

    fn def_in(&mut self, _m: &mut impl Moves, _frame: &mut Frame, ty: Ty, v: Val, r: PReg) {
        self.busy.insert(r);
        self.pending.push((v, ty, r));
    }

    /// Nothing lives in a register across instructions, so there is nothing to spill.
    fn clobber(&mut self, _m: &mut impl Moves, _frame: &mut Frame, _set: RegSet) {
    }

    /// Nothing lives in a register across instructions, so taking one only marks it busy.
    fn take_reg(&mut self, _m: &mut impl Moves, _frame: &mut Frame, r: PReg) {
        self.busy.insert(r);
    }

    fn temp(&mut self, _m: &mut impl Moves, _frame: &mut Frame, class: RegClass) -> PReg {
        self.free(class)
    }

    fn release_operands(&mut self) {
        self.busy = RegSet::EMPTY;
    }

    fn end_inst(&mut self, m: &mut impl Moves, frame: &mut Frame) {
        for (v, ty, r) in std::mem::take(&mut self.pending) {
            let home = self.home(frame, v);

            m.store_frame(ty, home, r);
        }

        self.busy = RegSet::EMPTY;
    }

    fn is_lazy(&self, _v: Val) -> bool {
        false
    }
}
