//! The register allocator behind [`FuncCx`](super::cx::FuncCx): greedy, block-local, in the same
//! pass as the lowering (plan section 2, "Register allocator").
//!
//! - Registers hold values only inside a block. A value used in another block than its
//!   definition (`ValInfo::crosses`) is stored to its home at its definition; other blocks load
//!   it. At a block's end every register is let go.
//! - An operand already in a register is used there; a result takes a free register, or a dying
//!   operand's (`def_reuse`). With none free, the value used farthest away (by last use) leaves:
//!   a value already in its home or lazy is dropped, any other is stored first.
//! - Lazy values (`analysis::Lazy`) are absorbed by their uses: an immediate, a frame or symbol
//!   address, a displacement, a compare-and-branch. A use that needs one in a register gets it
//!   made there, and it stays there for later uses in the block like any other value.
//! - Fixed registers (`use_reg_in`, `def_in`, `clobber`) move a value out of the way when a
//!   register is free, else drop or store it.
//!
//! Per-value and per-register state lives in [`State`], reused from function to function.
use jaic::ir::{Func, Inst, Ty, Val};

use super::analysis::{Facts, Lazy, sext};
use super::cx::{Addr, AddrBase, Fits, Moves, Src};
use super::frame::Frame;
use super::reference::Reference;
use crate::reg::{PReg, RegClass, RegInfo, RegSet};

/// Which allocator a build runs on.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Choice {
    /// [`Greedy`], the product.
    #[default]
    Greedy,
    /// The reference allocator, for comparing the two on the same programs.
    Reference,
}

/// The allocator the lowering runs on: [`Greedy`] unless the build chose the reference one.
pub enum Active<'f> {
    Greedy(Greedy<'f>),
    Reference(Reference),
}

macro_rules! dispatch {
    ($self:ident, $a:ident => $e:expr) => {
        match $self {
            Active::Greedy($a) => $e,
            Active::Reference($a) => $e,
        }
    };
}

impl<'f> Allocator<'f> for Active<'f> {
    fn new(func: &'f Func, facts: Facts<'f>, state: &'f mut State, regs: &'static RegInfo) -> Self {
        match state.choice {
            Choice::Greedy => Active::Greedy(Greedy::new(func, facts, state, regs)),
            Choice::Reference => Active::Reference(Reference::new(func, facts, state, regs)),
        }
    }

    fn use_reg(&mut self, m: &mut impl Moves, frame: &mut Frame, ty: Ty, v: Val) -> PReg {
        dispatch!(self, a => a.use_reg(m, frame, ty, v))
    }

    fn use_reg_in(&mut self, m: &mut impl Moves, frame: &mut Frame, ty: Ty, v: Val, r: PReg) {
        dispatch!(self, a => a.use_reg_in(m, frame, ty, v, r));
    }

    fn copy_to(&mut self, m: &mut impl Moves, frame: &mut Frame, ty: Ty, v: Val, r: PReg) {
        dispatch!(self, a => a.copy_to(m, frame, ty, v, r));
    }

    fn take_reg(&mut self, m: &mut impl Moves, frame: &mut Frame, r: PReg) {
        dispatch!(self, a => a.take_reg(m, frame, r));
    }

    fn use_src(
        &mut self,
        m: &mut impl Moves,
        frame: &mut Frame,
        ty: Ty,
        v: Val,
        fits: &impl Fits,
    ) -> Src {
        dispatch!(self, a => a.use_src(m, frame, ty, v, fits))
    }

    fn use_addr(
        &mut self,
        m: &mut impl Moves,
        frame: &mut Frame,
        ty: Ty,
        v: Val,
        fits: &impl Fits,
    ) -> Addr {
        dispatch!(self, a => a.use_addr(m, frame, ty, v, fits))
    }

    fn def_reg(&mut self, m: &mut impl Moves, frame: &mut Frame, ty: Ty, v: Val) -> PReg {
        dispatch!(self, a => a.def_reg(m, frame, ty, v))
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
        dispatch!(self, a => a.def_reuse(m, frame, ty, v, operand_ty, operand))
    }

    fn def_in(&mut self, m: &mut impl Moves, frame: &mut Frame, ty: Ty, v: Val, r: PReg) {
        dispatch!(self, a => a.def_in(m, frame, ty, v, r));
    }

    fn clobber(&mut self, m: &mut impl Moves, frame: &mut Frame, set: RegSet) {
        dispatch!(self, a => a.clobber(m, frame, set));
    }

    fn temp(&mut self, m: &mut impl Moves, frame: &mut Frame, class: RegClass) -> PReg {
        dispatch!(self, a => a.temp(m, frame, class))
    }

    #[inline(always)]
    fn release_operands(&mut self) {
        dispatch!(self, a => a.release_operands());
    }

    #[inline(always)]
    fn end_inst(&mut self, m: &mut impl Moves, frame: &mut Frame) {
        dispatch!(self, a => a.end_inst(m, frame));
    }

    fn is_lazy(&self, v: Val) -> bool {
        dispatch!(self, a => a.is_lazy(v))
    }

    fn lazy_def(&self, v: Val) -> Option<&'f Inst> {
        dispatch!(self, a => a.lazy_def(v))
    }

    fn home(&mut self, frame: &mut Frame, v: Val) -> i32 {
        dispatch!(self, a => a.home(frame, v))
    }
}

impl Active<'_> {
    /// `v`'s register when it is in one now, handed to this instruction until `end_inst`;
    /// nothing moves. `None` otherwise, and always from the reference allocator, so a hot form
    /// that asks falls back to the general path.
    #[inline(always)]
    pub(crate) fn held(&mut self, v: Val) -> Option<PReg> {
        match self {
            Active::Greedy(g) => g.held(v),
            Active::Reference(_) => None,
        }
    }
}

/// What [`FuncCx`](super::cx::FuncCx) needs from an allocator; see its methods for what each
/// promises. Implemented by [`Greedy`] and by the reference allocator, which tests compare it with.
pub trait Allocator<'f>: Sized {
    /// An allocator for `func`, analysed into `facts`, on a target with `regs`.
    fn new(func: &'f Func, facts: Facts<'f>, state: &'f mut State, regs: &'static RegInfo) -> Self;

    fn use_reg(&mut self, m: &mut impl Moves, frame: &mut Frame, ty: Ty, v: Val) -> PReg;

    fn use_reg_in(&mut self, m: &mut impl Moves, frame: &mut Frame, ty: Ty, v: Val, r: PReg);

    /// `v` copied into `r`, a register never handed out; nothing is tracked.
    fn copy_to(&mut self, m: &mut impl Moves, frame: &mut Frame, ty: Ty, v: Val, r: PReg);

    /// `r` is the instruction's own until `end_inst`; what lives there is moved or stored first.
    fn take_reg(&mut self, m: &mut impl Moves, frame: &mut Frame, r: PReg);

    fn use_src(
        &mut self,
        m: &mut impl Moves,
        frame: &mut Frame,
        ty: Ty,
        v: Val,
        fits: &impl Fits,
    ) -> Src {
        let _ = fits;

        Src::Reg(self.use_reg(m, frame, ty, v))
    }

    fn use_addr(
        &mut self,
        m: &mut impl Moves,
        frame: &mut Frame,
        ty: Ty,
        v: Val,
        fits: &impl Fits,
    ) -> Addr {
        let _ = fits;

        Addr {
            base: AddrBase::Reg(self.use_reg(m, frame, ty, v)),
            index: None,
            disp: 0,
        }
    }

    fn def_reg(&mut self, m: &mut impl Moves, frame: &mut Frame, ty: Ty, v: Val) -> PReg;

    fn def_reuse(
        &mut self,
        m: &mut impl Moves,
        frame: &mut Frame,
        ty: Ty,
        v: Val,
        operand_ty: Ty,
        operand: Val,
    ) -> PReg;

    fn def_in(&mut self, m: &mut impl Moves, frame: &mut Frame, ty: Ty, v: Val, r: PReg);

    fn clobber(&mut self, m: &mut impl Moves, frame: &mut Frame, set: RegSet);

    fn temp(&mut self, m: &mut impl Moves, frame: &mut Frame, class: RegClass) -> PReg;

    /// After a call: the registers of its operands (the arguments, the callee's address) are
    /// free for what takes the results.
    fn release_operands(&mut self);

    fn end_inst(&mut self, m: &mut impl Moves, frame: &mut Frame);

    fn is_lazy(&self, v: Val) -> bool;

    /// The definition of a lazy `v`, for the target to absorb (a lazy `Cmp` at its branch).
    fn lazy_def(&self, v: Val) -> Option<&'f Inst> {
        let _ = v;

        None
    }

    fn home(&mut self, frame: &mut Frame, v: Val) -> i32;
}

const NO_REG: u8 = u8::MAX;
const NO_VAL: u32 = u32::MAX;

/// The home holds the value (it never changes once stored: values are defined once).
const STORED: u8 = 1;
/// The target emitted a lazy definition after all: the value is an ordinary one.
const DEMOTED: u8 = 2;

/// One value's state: 8 bytes.
#[derive(Clone, Copy)]
struct VState {
    /// Frame offset of the home; 0 until one is needed.
    home: i32,
    reg: u8,
    flags: u8,
}

impl Default for VState {
    fn default() -> Self {
        VState {
            home: 0,
            reg: NO_REG,
            flags: 0,
        }
    }
}

/// The allocator's reusable memory.
pub struct State {
    vals: Vec<VState>,
    /// The value in each register, or `NO_VAL`.
    holder: [u32; 64],
    /// Values read by the instruction being lowered whose last use it is.
    used: Vec<Val>,
    /// Values defined by the instruction being lowered.
    defs: Vec<Val>,
    /// Which allocator [`Active`] is.
    pub(crate) choice: Choice,
}

impl Default for State {
    fn default() -> Self {
        State {
            vals: Vec::new(),
            holder: [NO_VAL; 64],
            used: Vec::new(),
            defs: Vec::new(),
            choice: Choice::Greedy,
        }
    }
}

/// The greedy block-local allocator for one function.
pub struct Greedy<'f> {
    func: &'f Func,
    facts: Facts<'f>,
    s: &'f mut State,
    regs: &'static RegInfo,
    /// Registers handed out to the instruction being lowered.
    busy: RegSet,
    /// Registers holding a value.
    held: RegSet,
    /// Registers this instruction destroys (`clobber`, `take_reg`, `copy_to`): no value that
    /// must outlive it is put there before `end_inst`.
    clobbered: RegSet,
    pos: u32,
    block: usize,
}

/// `lea r, addr + k`, in steps when the displacement passes 32 bits.
fn lea_steps(m: &mut impl Moves, r: PReg, mut addr: Addr, k: i64) {
    let mut left = i64::from(addr.disp) + k;

    loop {
        let d = left.clamp(i64::from(i32::MIN), i64::from(i32::MAX));

        addr.disp = d as i32;
        left -= d;

        if addr.base != AddrBase::Reg(r) || addr.disp != 0 {
            m.lea(r, &addr);
        }

        if left == 0 {
            return;
        }

        addr = Addr {
            base: AddrBase::Reg(r),
            index: None,
            disp: 0,
        };
    }
}

/// Every displacement fits: for `lea`, which takes any.
struct AnyDisp;

impl Fits for AnyDisp {
    fn imm(&self, _: i64) -> bool {
        false
    }

    fn disp(&self, _: i64) -> bool {
        true
    }

    fn index(&self) -> bool {
        false
    }
}

fn preg(index: u8) -> PReg {
    if index < 32 {
        PReg::int(index)
    } else {
        PReg::float(index - 32)
    }
}

impl Greedy<'_> {
    fn lazy(&self, v: Val) -> Lazy {
        if self.s.vals[v.0 as usize].flags & DEMOTED != 0 {
            Lazy::None
        } else {
            self.facts.info[v.0 as usize].lazy
        }
    }

    fn last_use(&self, v: Val) -> u32 {
        self.facts.info[v.0 as usize].last_use
    }

    fn reg_of(&self, v: Val) -> Option<PReg> {
        let r = self.s.vals[v.0 as usize].reg;

        (r != NO_REG).then(|| preg(r))
    }

    fn holder(&self, r: PReg) -> Option<Val> {
        let h = self.s.holder[r.index()];

        (h != NO_VAL).then_some(Val(h))
    }

    /// Whether `v`'s home holds it wherever it is used: it was stored, or it is used in other
    /// blocks and so is stored at its definition (which a block laid out earlier may not have
    /// met yet).
    fn in_home(&self, v: Val) -> bool {
        self.s.vals[v.0 as usize].flags & STORED != 0
            || (self.facts.info[v.0 as usize].crosses && self.lazy(v) == Lazy::None)
    }

    /// Whether leaving `v`'s register loses nothing: it is in its home, or made again on use.
    fn droppable(&self, v: Val) -> bool {
        self.in_home(v)
            || matches!(
                self.lazy(v),
                Lazy::Const | Lazy::Frame | Lazy::Sym | Lazy::Offset
            )
    }

    /// Stores the result `v`, used in other blocks, to its home (lazy values are made again).
    #[inline(never)]
    fn store_result(&mut self, m: &mut impl Moves, frame: &mut Frame, v: Val) {
        if self.lazy(v) != Lazy::None {
            return;
        }

        let r = self
            .reg_of(v)
            .expect("a result stays in its register until end_inst");
        let home = self.home_of(frame, v);

        m.store_frame(self.func.vals[v.0 as usize], home, r);
        self.s.vals[v.0 as usize].flags |= STORED;
    }

    /// What is left in a register this instruction destroys is gone, results apart. Such a value
    /// was loaded or made there, so its home or definition still has it.
    #[inline(never)]
    fn drop_clobbered(&mut self) {
        for r in self.held.intersect(self.clobbered).iter() {
            if let Some(v) = self.holder(r)
                && !self.s.defs.contains(&v)
            {
                debug_assert!(self.droppable(v) || self.last_use(v) <= self.pos);
                self.unbind(r);
            }
        }
    }

    /// At a block's end every register is let go.
    #[inline(never)]
    fn end_block(&mut self) {
        for r in self.held.iter() {
            self.unbind(r);
        }

        self.block += 1;
    }

    /// `v` is read by this instruction. Only a value whose last use this is needs remembering:
    /// `end_inst` frees its register.
    fn note_used(&mut self, v: Val) {
        if self.last_use(v) <= self.pos {
            self.s.used.push(v);
        }
    }

    fn bind(&mut self, v: Val, r: PReg) {
        self.s.holder[r.index()] = v.0;
        self.s.vals[v.0 as usize].reg = r.index() as u8;
        self.held.insert(r);
    }

    fn unbind(&mut self, r: PReg) {
        if let Some(v) = self.holder(r) {
            self.s.vals[v.0 as usize].reg = NO_REG;
        }

        self.s.holder[r.index()] = NO_VAL;
        self.held.remove(r);
    }

    /// Stores `v` (in `r`) to its home unless leaving `r` loses nothing.
    fn save(&mut self, m: &mut impl Moves, frame: &mut Frame, v: Val, r: PReg) {
        if self.droppable(v) {
            return;
        }

        let home = self.home_of(frame, v);

        m.store_frame(self.func.vals[v.0 as usize], home, r);
        self.s.vals[v.0 as usize].flags |= STORED;
    }

    /// [`Active::held`]: `use_reg` when the value is in a register already.
    #[inline(always)]
    fn held(&mut self, v: Val) -> Option<PReg> {
        let r = self.reg_of(v)?;

        self.busy.insert(r);
        self.note_used(v);
        Some(r)
    }

    /// A register of `class` that holds nothing and is not handed out, outside `avoid`.
    fn free_reg(&self, class: RegClass, avoid: RegSet) -> Option<PReg> {
        let taken = self.busy.union(self.held).union(avoid);

        self.regs.allocatable[class.index()]
            .iter()
            .copied()
            .find(|&r| !taken.contains(r))
    }

    /// A register of `class` for this instruction: a free one, else the one whose value is used
    /// farthest away, emptied. `None` when every one is handed out.
    fn try_take(&mut self, m: &mut impl Moves, frame: &mut Frame, class: RegClass) -> Option<PReg> {
        if let Some(r) = self.free_reg(class, RegSet::EMPTY) {
            return Some(r);
        }

        let mut best: Option<(PReg, u64)> = None;

        for &r in self.regs.allocatable[class.index()] {
            if self.busy.contains(r) {
                continue;
            }

            let Some(v) = self.holder(r) else {
                return Some(r);
            };
            let last = self.last_use(v);
            // Dead values first, then the farthest last use; on a tie, one that leaves for free.
            let score = if last < self.pos {
                u64::MAX
            } else {
                (u64::from(last) << 1) | u64::from(self.droppable(v))
            };

            if best.is_none_or(|(_, s)| score > s) {
                best = Some((r, score));
            }
        }

        let (r, _) = best?;
        let v = self.holder(r).expect("a candidate register holds a value");

        if self.last_use(v) >= self.pos {
            self.save(m, frame, v, r);
        }

        self.unbind(r);
        Some(r)
    }

    fn take(&mut self, m: &mut impl Moves, frame: &mut Frame, class: RegClass) -> PReg {
        self.try_take(m, frame, class)
            .expect("an instruction needs more registers than the target has")
    }

    /// Empties `r` for a fixed use: its value, when still needed, moves to a free register
    /// outside `avoid`, or is stored.
    fn vacate(&mut self, m: &mut impl Moves, frame: &mut Frame, r: PReg, avoid: RegSet) {
        let Some(w) = self.holder(r) else {
            return;
        };

        self.unbind(r);

        if self.last_use(w) < self.pos || (self.last_use(w) == self.pos && self.s.used.contains(&w))
        {
            return;
        }

        // Not into a register this instruction destroys: the value must outlive it.
        let avoid = avoid.union(self.clobbered).union(RegSet::of(&[r]));

        if let Some(to) = self.free_reg(r.class(), avoid) {
            m.mov(self.func.vals[w.0 as usize], to, r);
            self.bind(w, to);
        } else {
            self.save(m, frame, w, r);
        }
    }

    /// Puts `v`'s value into `r` (already handed out, holding nothing): made when lazy, else
    /// loaded from its home.
    fn fill(&mut self, m: &mut impl Moves, frame: &mut Frame, ty: Ty, v: Val, r: PReg) {
        match self.lazy(v) {
            Lazy::Const => {
                let Some(Inst::IConst {
                    value, ..
                }) = self.facts.def(self.func, v)
                else {
                    unreachable!("a lazy constant is defined by IConst");
                };

                m.load_const(ty, r, *value);
            }
            Lazy::Frame | Lazy::Sym => {
                let addr = self.resolve(m, frame, v, &AnyDisp);

                m.lea(r, &addr);
            }
            Lazy::Offset => {
                let (root, k) = self.chain(v);
                let base = match (self.reg_of(root), self.lazy(root)) {
                    (Some(s), _) => Addr {
                        base: AddrBase::Reg(s),
                        index: None,
                        disp: 0,
                    },
                    (None, Lazy::Frame | Lazy::Sym) => self.resolve(m, frame, root, &AnyDisp),
                    // The base is made or loaded into `r` itself: no second register.
                    _ => {
                        let ty = self.func.vals[root.0 as usize];

                        self.fill(m, frame, ty, root, r);
                        Addr {
                            base: AddrBase::Reg(r),
                            index: None,
                            disp: 0,
                        }
                    }
                };

                lea_steps(m, r, base, k);
            }
            Lazy::Cmp => panic!(
                "value {} is a lazy compare: its branch absorbs it (FuncCx::lazy_def)",
                v.0
            ),
            Lazy::None => {
                assert!(
                    self.in_home(v),
                    "value {} is used but is neither in a register nor in its home",
                    v.0
                );

                let home = self.home_of(frame, v);

                m.load_frame(ty, r, home);
            }
        }
    }

    /// The address a lazy address value is, folded as far as `fits` allows.
    fn resolve(&mut self, m: &mut impl Moves, frame: &mut Frame, v: Val, fits: &impl Fits) -> Addr {
        let reg = |r| Addr {
            base: AddrBase::Reg(r),
            index: None,
            disp: 0,
        };

        match (self.lazy(v), self.facts.def(self.func, v)) {
            (
                Lazy::Frame,
                Some(Inst::SlotAddr {
                    slot, ..
                }),
            ) => {
                let disp = frame.slot(*slot);

                if fits.disp(i64::from(disp)) {
                    Addr {
                        base: AddrBase::Frame,
                        index: None,
                        disp,
                    }
                } else {
                    reg(self.use_reg(m, frame, Ty::Ptr, v))
                }
            }
            (Lazy::Sym, _) => Addr {
                base: AddrBase::Sym(self.facts.sym(v)),
                index: None,
                disp: 0,
            },
            (Lazy::Offset, _) => {
                if let Some(r) = self.reg_of(v) {
                    self.busy.insert(r);
                    self.note_used(v);

                    return reg(r);
                }

                let (root, k) = self.chain(v);
                // `None`: the root in a register, loaded or made once the displacement fits.
                let (base, at) = match (self.lazy(root), self.facts.def(self.func, root)) {
                    _ if self.reg_of(root).is_some() => (None, 0),
                    (
                        Lazy::Frame,
                        Some(Inst::SlotAddr {
                            slot, ..
                        }),
                    ) => (Some(AddrBase::Frame), frame.slot(*slot)),
                    (Lazy::Sym, _) => (Some(AddrBase::Sym(self.facts.sym(root))), 0),
                    _ => (None, 0),
                };
                let disp = i64::from(at) + k;

                match i32::try_from(disp) {
                    Ok(d) if fits.disp(disp) => {
                        let base = base.unwrap_or_else(|| {
                            let ty = self.func.vals[root.0 as usize];

                            AddrBase::Reg(self.use_reg(m, frame, ty, root))
                        });

                        Addr {
                            base,
                            index: None,
                            disp: d,
                        }
                    }
                    _ => reg(self.use_reg(m, frame, Ty::Ptr, v)),
                }
            }
            _ => reg(self.use_reg(m, frame, self.func.vals[v.0 as usize], v)),
        }
    }

    fn use_addr_of(
        &mut self,
        m: &mut impl Moves,
        frame: &mut Frame,
        v: Val,
        fits: &impl Fits,
    ) -> Addr {
        match self.lazy(v) {
            Lazy::Frame | Lazy::Sym | Lazy::Offset => self.resolve(m, frame, v, fits),
            _ => {
                let ty = self.func.vals[v.0 as usize];

                Addr {
                    base: AddrBase::Reg(self.use_reg(m, frame, ty, v)),
                    index: None,
                    disp: 0,
                }
            }
        }
    }

    /// The value a lazy offset chain starts from (in a register, or not a lazy offset) and the
    /// displacement from it. The analysis keeps chains short.
    fn chain(&self, mut v: Val) -> (Val, i64) {
        let mut k = 0;

        while self.lazy(v) == Lazy::Offset && self.reg_of(v).is_none() {
            let Some(&Inst::PtrAdd {
                base,
                offset,
                ..
            }) = self.facts.def(self.func, v)
            else {
                unreachable!("a lazy offset is defined by PtrAdd");
            };

            k += self.const_of(offset);
            v = base;
        }

        (v, k)
    }

    /// `v`'s home, made on first need.
    fn home_of(&mut self, frame: &mut Frame, v: Val) -> i32 {
        let st = &mut self.s.vals[v.0 as usize];

        if st.home == 0 {
            st.home = frame.alloc_home();
        }

        st.home
    }

    /// The value of the constant a lazy `PtrAdd` adds (the analysis made sure it fits 32 bits).
    fn const_of(&self, offset: Val) -> i64 {
        let Some(Inst::IConst {
            ty,
            value,
            ..
        }) = self.facts.def(self.func, offset)
        else {
            unreachable!("a lazy PtrAdd adds a constant");
        };

        sext(*ty, *value)
    }

    /// Records that this instruction defines `v` in `r` (handed out, holding nothing).
    fn define(&mut self, v: Val, r: PReg) {
        let st = &mut self.s.vals[v.0 as usize];

        if matches!(self.facts.info[v.0 as usize].lazy, Lazy::Offset | Lazy::Cmp) {
            st.flags |= DEMOTED;
        }

        self.busy.insert(r);
        self.bind(v, r);
        self.s.defs.push(v);
    }
}

impl<'f> Allocator<'f> for Greedy<'f> {
    fn new(func: &'f Func, facts: Facts<'f>, state: &'f mut State, regs: &'static RegInfo) -> Self {
        state.vals.clear();
        state.vals.resize(func.vals.len(), VState::default());
        state.holder = [NO_VAL; 64];
        state.used.clear();
        state.defs.clear();

        Greedy {
            func,
            facts,
            s: state,
            regs,
            busy: RegSet::EMPTY,
            held: RegSet::EMPTY,
            clobbered: RegSet::EMPTY,
            pos: 0,
            block: 0,
        }
    }

    fn use_reg(&mut self, m: &mut impl Moves, frame: &mut Frame, ty: Ty, v: Val) -> PReg {
        if let Some(r) = self.reg_of(v) {
            self.busy.insert(r);
            self.note_used(v);

            return r;
        }

        let r = self.take(m, frame, RegClass::of(ty));

        self.busy.insert(r);
        self.fill(m, frame, ty, v, r);
        self.bind(v, r);
        self.note_used(v);
        r
    }

    fn use_reg_in(&mut self, m: &mut impl Moves, frame: &mut Frame, ty: Ty, v: Val, r: PReg) {
        assert_eq!(r.class(), RegClass::of(ty), "value {} in {r:?}", v.0);

        if self.reg_of(v) == Some(r) {
            self.busy.insert(r);
            self.note_used(v);

            return;
        }

        // `r` may have served an earlier step of this instruction (an aggregate's address before
        // the argument registers are filled): what it holds moves out or is dropped.
        self.vacate(m, frame, r, self.busy);
        self.busy.insert(r);

        if self.clobbered.contains(r) {
            // The instruction destroys `r`: `v` is put there but not left there.
            if let Some(s) = self.reg_of(v) {
                m.mov(ty, r, s);
            } else {
                self.fill(m, frame, ty, v, r);

                if self.last_use(v) > self.pos {
                    self.save(m, frame, v, r);
                }
            }

            self.note_used(v);

            return;
        }

        match self.reg_of(v) {
            Some(s) if self.busy.contains(s) => m.mov(ty, r, s),
            Some(s) => {
                m.mov(ty, r, s);
                self.unbind(s);
                self.bind(v, r);
            }
            None => {
                self.fill(m, frame, ty, v, r);
                self.bind(v, r);
            }
        }

        self.note_used(v);
    }

    fn copy_to(&mut self, m: &mut impl Moves, frame: &mut Frame, ty: Ty, v: Val, r: PReg) {
        // An allocatable register is emptied and kept from everything else until `end_inst`.
        if self.regs.allocatable[r.class().index()].contains(&r) {
            if self.holder(r) != Some(v) || !self.busy.contains(r) {
                self.vacate(m, frame, r, self.busy);
            }

            self.busy.insert(r);
            self.clobbered.insert(r);
        }

        match self.reg_of(v) {
            Some(s) if s == r => {}
            Some(s) => m.mov(ty, r, s),
            None => self.fill(m, frame, ty, v, r),
        }
    }

    fn take_reg(&mut self, m: &mut impl Moves, frame: &mut Frame, r: PReg) {
        if !self.busy.contains(r) {
            self.vacate(m, frame, r, self.busy);
        }

        self.busy.insert(r);
        self.clobbered.insert(r);
    }

    fn use_src(
        &mut self,
        m: &mut impl Moves,
        frame: &mut Frame,
        ty: Ty,
        v: Val,
        fits: &impl Fits,
    ) -> Src {
        if let Some(Inst::IConst {
            ty: cty,
            value,
            ..
        }) = self.facts.def(self.func, v)
        {
            let imm = sext(*cty, *value);

            if fits.imm(imm) {
                self.note_used(v);
                return Src::Imm(imm);
            }
        }

        Src::Reg(self.use_reg(m, frame, ty, v))
    }

    fn use_addr(
        &mut self,
        m: &mut impl Moves,
        frame: &mut Frame,
        _ty: Ty,
        v: Val,
        fits: &impl Fits,
    ) -> Addr {
        self.use_addr_of(m, frame, v, fits)
    }

    fn def_reg(&mut self, m: &mut impl Moves, frame: &mut Frame, ty: Ty, v: Val) -> PReg {
        let r = self.take(m, frame, RegClass::of(ty));

        self.define(v, r);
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
        let class = RegClass::of(ty);

        assert_eq!(
            class,
            RegClass::of(operand_ty),
            "def_reuse across register classes"
        );
        self.note_used(operand);

        let Some(s) = self.reg_of(operand) else {
            // Made or loaded straight into the result's register.
            let r = self.take(m, frame, class);

            self.busy.insert(r);
            self.fill(m, frame, operand_ty, operand, r);
            self.define(v, r);

            return r;
        };
        let was_busy = self.busy.contains(s);

        if !was_busy && self.last_use(operand) <= self.pos {
            // The operand dies here: its register becomes the result's.
            self.unbind(s);
            self.define(v, s);

            return s;
        }

        self.busy.insert(s);

        if let Some(r) = self.try_take(m, frame, class) {
            m.mov(ty, r, s);
            self.define(v, r);

            return r;
        }

        // No other register: the operand leaves for its home and the result takes its register.
        assert!(
            !was_busy,
            "an instruction needs more registers than the target has"
        );
        self.save(m, frame, operand, s);
        self.unbind(s);
        self.busy.remove(s);
        self.define(v, s);
        s
    }

    fn def_in(&mut self, m: &mut impl Moves, frame: &mut Frame, _ty: Ty, v: Val, r: PReg) {
        self.vacate(m, frame, r, self.busy);
        self.define(v, r);
    }

    fn clobber(&mut self, m: &mut impl Moves, frame: &mut Frame, set: RegSet) {
        self.clobbered = self.clobbered.union(set);

        for r in set.intersect(self.held).iter() {
            self.vacate(m, frame, r, self.busy.union(set));
        }
    }

    fn temp(&mut self, m: &mut impl Moves, frame: &mut Frame, class: RegClass) -> PReg {
        let r = self.take(m, frame, class);

        self.busy.insert(r);
        r
    }

    #[inline(always)]
    fn release_operands(&mut self) {
        self.busy = RegSet::EMPTY;
    }

    #[inline(always)]
    fn end_inst(&mut self, m: &mut impl Moves, frame: &mut Frame) {
        // Most instructions destroy no register, do not end their block and define values that
        // stay in their registers: only the operands that die here are let go.
        let pos = self.pos;

        if self.clobbered.is_empty()
            && self.facts.block_ends.get(self.block) != Some(&pos)
            && self.s.defs.iter().all(|&v| {
                let info = &self.facts.info[v.0 as usize];

                !info.crosses && info.last_use > pos
            })
        {
            for i in 0..self.s.used.len() {
                if let Some(r) = self.reg_of(self.s.used[i]) {
                    self.unbind(r);
                }
            }

            self.s.used.clear();
            self.s.defs.clear();
            self.busy = RegSet::EMPTY;
            self.pos += 1;

            return;
        }

        self.finish_inst(m, frame);
    }

    fn is_lazy(&self, v: Val) -> bool {
        self.lazy(v) != Lazy::None
    }

    fn lazy_def(&self, v: Val) -> Option<&'f Inst> {
        if self.is_lazy(v) {
            self.facts.def(self.func, v)
        } else {
            None
        }
    }

    /// The lowering asks for a home to read the value there (a debug variable's address) or to
    /// store a value that never passes through a register (a stack parameter or result); either
    /// way the home holds the value from here on.
    fn home(&mut self, frame: &mut Frame, v: Val) -> i32 {
        let h = self.home_of(frame, v);

        self.s.vals[v.0 as usize].flags |= STORED;
        h
    }
}

impl Greedy<'_> {
    /// [`Allocator::end_inst`] when the instruction defined or used values, destroyed registers
    /// or ends its block.
    #[inline(never)]
    fn finish_inst(&mut self, m: &mut impl Moves, frame: &mut Frame) {
        let pos = self.pos;

        for i in 0..self.s.defs.len() {
            let v = self.s.defs[i];
            let info = self.facts.info[v.0 as usize];

            if info.crosses && self.s.vals[v.0 as usize].flags & STORED == 0 {
                self.store_result(m, frame, v);
            }

            if info.last_use <= pos {
                let r = self
                    .reg_of(v)
                    .expect("a result stays in its register until end_inst");

                self.unbind(r);
            }
        }

        if !self.held.intersect(self.clobbered).is_empty() {
            self.drop_clobbered();
        }

        for i in 0..self.s.used.len() {
            if let Some(r) = self.reg_of(self.s.used[i]) {
                self.unbind(r);
            }
        }

        self.s.used.clear();
        self.s.defs.clear();
        self.busy = RegSet::EMPTY;
        self.clobbered = RegSet::EMPTY;

        if self.facts.block_ends.get(self.block) == Some(&pos) {
            self.end_block();
        }

        self.pos += 1;
    }
}
