//! Ours: a made-up machine for testing register allocators, shared by `tests/allocator.rs` and the
//! `direct_alloc` fuzz target.
//!
//! - [`generate`] makes a random function whose definitions dominate their uses: straight-line
//!   code, diamonds, loops, calls, a fixed-register division, temporaries, block order shuffled.
//! - [`lower`] drives `FuncCx` the way a target does and records every move the allocator asks
//!   for and every machine instruction with the operands it got.
//! - [`check`] executes the record symbolically: each operand must hold the IR value it names,
//!   a value used in another block must have been stored in its home in its own block, and a
//!   register a call or temporary destroyed is never read.
#![allow(dead_code, unreachable_pub)]

use std::collections::{BTreeMap, BTreeSet};

use jaic::ir::{
    BinOp, Builder, CallInst, Callee, CmpOp, Conv, ConvOp, Func, FuncId, GlobalId, Inst, Sig,
    SlotId, Term, Ty, UnOp, Val,
};
use jaic_direct::func::alloc::Allocator;
use jaic_direct::func::analysis::{Analysis, sext};
use jaic_direct::func::cx::{Addr, AddrBase, Fits, FuncCx, Moves, Src};
use jaic_direct::func::frame::Frame;
use jaic_direct::reg::{PReg, RegClass, RegInfo, RegSet};
use jaic_object::SymId;

mod check;
mod funcs;
mod target;

pub use check::*;
pub use funcs::*;
pub use target::*;

// Random source.

/// Bytes first (for the fuzzer), then a `SplitMix64` stream.
pub struct Rng<'a> {
    bytes: &'a [u8],
    state: u64,
}

impl<'a> Rng<'a> {
    pub fn new(seed: u64) -> Rng<'static> {
        Rng {
            bytes: &[],
            state: seed,
        }
    }

    pub fn from_bytes(bytes: &'a [u8]) -> Rng<'a> {
        Rng {
            bytes,
            state: bytes.len() as u64,
        }
    }

    pub fn next(&mut self) -> u64 {
        if let Some((&b, rest)) = self.bytes.split_first() {
            self.bytes = rest;
            return u64::from(b);
        }

        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);

        let mut z = self.state;

        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }

    pub fn chance(&mut self, one_in: u64) -> bool {
        self.below(one_in) == 0
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> Option<T> {
        (!items.is_empty()).then(|| items[self.below(items.len() as u64) as usize])
    }
}

// The machine.

const fn int_regs() -> [PReg; 6] {
    [
        PReg::int(0),
        PReg::int(1),
        PReg::int(2),
        PReg::int(3),
        PReg::int(4),
        PReg::int(5),
    ]
}

const fn float_regs() -> [PReg; 6] {
    [
        PReg::float(0),
        PReg::float(1),
        PReg::float(2),
        PReg::float(3),
        PReg::float(4),
        PReg::float(5),
    ]
}

static INTS: [PReg; 6] = int_regs();
static FLOATS: [PReg; 6] = float_regs();

const fn info(k: usize) -> RegInfo {
    RegInfo {
        allocatable: [INTS.split_at(k).0, FLOATS.split_at(k).0],
        scratch: [PReg::int(14), PReg::float(14)],
        frame: PReg::int(15),
        stack: PReg::int(13),
    }
}

static MACHINES: [RegInfo; 5] = [info(2), info(3), info(4), info(5), info(6)];

/// The register table of a machine with `k` (2 to 6) registers per class.
pub fn regs(k: usize) -> &'static RegInfo {
    &MACHINES[k - 2]
}

const R0: PReg = PReg::int(0);
const R1: PReg = PReg::int(1);
const R2: PReg = PReg::int(2);
/// The integer scratch register: `copy_to` may fill it; the allocator never hands it out.
const SCRATCH: PReg = PReg::int(14);
const F0: PReg = PReg::float(0);
const F1: PReg = PReg::float(1);

/// What the machine's instructions take.
pub struct MockFits {
    /// Displacements beyond 255 do not fit.
    pub tight: bool,
}

impl Fits for MockFits {
    fn imm(&self, value: i64) -> bool {
        (-2048..2048).contains(&value)
    }

    fn disp(&self, disp: i64) -> bool {
        !self.tight || (-256..256).contains(&disp)
    }

    fn index(&self) -> bool {
        false
    }
}

/// An operand as the machine instruction got it.
#[derive(Clone, Debug, PartialEq)]
pub enum Operand {
    Reg(PReg),
    Imm(i64),
    Addr(Addr),
}

/// One recorded event.
#[derive(Clone, Debug, PartialEq)]
pub enum Ev {
    Block(u32),
    Mov(PReg, PReg),
    Const(Ty, PReg, u64),
    Load(PReg, i32),
    Store(i32, PReg),
    Lea(PReg, Addr),
    /// A machine instruction: reads `uses`, then destroys `kills`, then writes `defs`.
    Op {
        uses: Vec<(Val, Operand)>,
        kills: RegSet,
        defs: Vec<(Val, PReg)>,
    },
    /// A value arrives in a register (a parameter, a call's result after the call).
    Def(Val, PReg),
    /// The target emitted nothing for this definition.
    Lazy(Val),
    /// The target's own stack, to keep registers across a sequence.
    Push(PReg),
    Pop(PReg),
}

/// The recording target.
#[derive(Default)]
pub struct Record {
    pub evs: Vec<Ev>,
}

impl Moves for Record {
    fn mov(&mut self, _: Ty, dst: PReg, src: PReg) {
        self.evs.push(Ev::Mov(dst, src));
    }

    fn load_const(&mut self, ty: Ty, dst: PReg, bits: u64) {
        self.evs.push(Ev::Const(ty, dst, bits));
    }

    fn load_frame(&mut self, _: Ty, dst: PReg, disp: i32) {
        self.evs.push(Ev::Load(dst, disp));
    }

    fn store_frame(&mut self, _: Ty, disp: i32, src: PReg) {
        self.evs.push(Ev::Store(disp, src));
    }

    fn lea(&mut self, dst: PReg, addr: &Addr) {
        self.evs.push(Ev::Lea(dst, *addr));
    }
}

impl Record {
    /// Stores and loads of homes.
    pub fn spills_and_reloads(&self) -> (usize, usize) {
        let stores = self
            .evs
            .iter()
            .filter(|e| matches!(e, Ev::Store(..)))
            .count();
        let loads = self
            .evs
            .iter()
            .filter(|e| matches!(e, Ev::Load(..)))
            .count();

        (stores, loads)
    }
}
