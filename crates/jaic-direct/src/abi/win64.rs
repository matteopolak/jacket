//! Microsoft x64: the argument and result locations of "x64 calling convention" and "x64 type and
//! storage layout" (Microsoft Learn, C++ ABI documentation).
//!
//! `SigPlan` has already classified every aggregate: of 1, 2, 4 or 8 bytes it is one integer
//! piece, anything else is the address of a caller copy. This file hands out the slots. The
//! rules it applies:
//!
//! - Arguments are numbered by position, and the first four take `rcx, rdx, r8, r9` (integer
//!   class, pointers, aggregates) or `xmm0..xmm3` (floats) by their number; the other register
//!   of a slot stays unused. The fifth and later arguments take 8-byte stack slots from offset
//!   32, above the 32 bytes of home space the caller always reserves.
//! - The hidden result pointer is an argument of its own: slot 0, or slot 1 when the function is
//!   a C++ member function (`SigPlan::ret_after_this`, after the object pointer).
//! - A small aggregate is one integer in its slot (also when its members are floats); on the
//!   stack it is the 8-byte slot. Any other aggregate is a caller copy and its address takes
//!   the slot: [`ArgPlan::Indirect`]. An aggregate with no bytes takes no slot.
//! - Results: `rax`, or `xmm0` for a float; an aggregate result of 1, 2, 4 or 8 bytes is in `rax`,
//!   any other through the hidden pointer, which comes back in `rax`.
//! - A variadic floating-point argument that lands in a register slot is also needed in the
//!   integer register of that slot, where the callee's `va_arg` looks: its location is the
//!   `xmmN` register and the caller must copy it to `[rcx, rdx, r8, r9][N]` too.
//!
//! A `Conv::Jai` signature has only scalars and the same slots. Two integer results are in
//! `rax:rdx` and one float in `xmm0`, as LLVM and Cranelift return them; later results come back
//! in 8-byte slots after the arguments, from `RetPlan::Scalars::spill`.
use jaic::abi::{ParamPlan, Passing, RetPlan as CRet, SigPlan};
use jaic::ir::{AggLayout, Sig, Ty};

use super::{ArgLoc, ArgPlan, CallConv, CallPlan, Piece, PieceTy, RetPlan};
use crate::reg::{PReg, RegSet};

pub(super) struct Win64;

const INTS: [PReg; 4] = [PReg::int(1), PReg::int(2), PReg::int(8), PReg::int(9)];

const FLOATS: [PReg; 4] = [
    PReg::float(0),
    PReg::float(1),
    PReg::float(2),
    PReg::float(3),
];

const RET_INT: PReg = PReg::int(0);
/// The registers of a Jai signature's integer results (`rax:rdx`).
const RET_INTS: [PReg; 2] = [RET_INT, PReg::int(2)];
const RET_FLOAT: PReg = PReg::float(0);

/// The bytes the caller reserves below the stack arguments.
const HOME_SPACE: u32 = 32;

/// The next argument slot number and the end of the stack arguments.
struct Cursor {
    slot: usize,
    stack: u32,
}

impl Cursor {
    /// The slot taken by an argument: register `list[slot]` if there is one.
    fn take(&mut self, list: [PReg; 4]) -> ArgLoc {
        let slot = self.slot;

        self.slot += 1;

        match list.get(slot) {
            Some(&r) => ArgLoc::Reg(r),
            None => self.stack_slot(),
        }
    }

    /// One 8-byte stack slot.
    fn stack_slot(&mut self) -> ArgLoc {
        let offset = self.stack;

        self.stack += 8;

        ArgLoc::Stack {
            offset,
        }
    }
}

fn clobbers() -> RegSet {
    let mut set = RegSet::EMPTY;

    for hw in [0, 1, 2, 8, 9, 10, 11] {
        set.insert(PReg::int(hw));
    }

    for hw in 0..6 {
        set.insert(PReg::float(hw));
    }

    set
}

/// The integer piece of an aggregate of `size` bytes.
fn int_piece(size: u64) -> Piece {
    Piece {
        ty: match size {
            1 => PieceTy::I8,
            2 => PieceTy::I16,
            4 => PieceTy::I32,
            _ => PieceTy::I64,
        },
        offset: 0,
    }
}

impl CallConv for Win64 {
    fn plan(&self, _sig: &Sig, plan: &SigPlan) -> CallPlan {
        let mut cur = Cursor {
            slot: 0,
            stack: HOME_SPACE,
        };
        let sret = matches!(plan.ret, CRet::Sret);
        // The hidden pointer follows the object pointer of a member function, which is the
        // first argument; otherwise it is the first slot.
        let after_this = plan.ret_after_this;
        let mut ret_loc = (sret && !after_this).then(|| cur.take(INTS));
        let mut args = Vec::with_capacity(plan.params.len());
        let mut float_copies = Vec::new();

        for (index, param) in plan.params.iter().enumerate() {
            args.push(match param {
                ParamPlan::Dropped => ArgPlan::Dropped,
                ParamPlan::Scalar(ty) => {
                    let slot = cur.slot;
                    let loc = if ty.is_float() {
                        cur.take(FLOATS)
                    } else {
                        cur.take(INTS)
                    };

                    if ty.is_float() && plan.is_variadic_arg(index) && slot < INTS.len() {
                        float_copies.push((index, INTS[slot]));
                    }

                    ArgPlan::Scalar {
                        ty: *ty,
                        loc,
                    }
                }
                ParamPlan::Agg(layout, passing) => aggregate(&mut cur, layout, passing),
            });

            if sret && after_this && index == 0 {
                ret_loc = Some(cur.take(INTS));
            }
        }

        if sret && ret_loc.is_none() {
            ret_loc = Some(cur.take(INTS));
        }

        let ret = match &plan.ret {
            CRet::Registers(layout, pieces) => RetPlan::Pieces(if pieces.is_empty() {
                Vec::new()
            } else {
                vec![(int_piece(layout.size), RET_INT)]
            }),
            CRet::Sret => RetPlan::Sret {
                loc: ret_loc.expect("a hidden pointer slot"),
                returned_in: Some(RET_INT),
            },
            CRet::Scalars(tys) => scalar_ret(&mut cur, tys),
        };

        CallPlan {
            args,
            ret,
            stack_bytes: cur.stack.next_multiple_of(16),
            vector_count_in_al: None,
            float_copies,
            clobbers: clobbers(),
        }
    }

    fn stack_align(&self) -> u32 {
        16
    }
}

/// Scalar results: `rax:rdx` and `xmm0`, in order until one does not fit, and then the rest in
/// 8-byte slots after the arguments.
fn scalar_ret(cur: &mut Cursor, tys: &[Ty]) -> RetPlan {
    let (mut ints, mut float) = (RET_INTS.iter(), Some(RET_FLOAT));
    let mut in_regs = Vec::new();

    for &ty in tys {
        let reg = if ty.is_float() {
            float.take()
        } else {
            ints.next().copied()
        };
        let Some(reg) = reg else {
            break;
        };

        in_regs.push(reg);
    }

    let spilled = tys.len() - in_regs.len();
    let spill = (spilled > 0).then(|| {
        let offset = cur.stack;

        cur.stack += 8 * spilled as u32;

        ArgLoc::Stack {
            offset,
        }
    });

    RetPlan::Scalars {
        in_regs,
        spill,
    }
}

/// Where a by-value aggregate goes: an integer slot for 1, 2, 4 or 8 bytes, else a copy.
fn aggregate(cur: &mut Cursor, layout: &AggLayout, passing: &Passing) -> ArgPlan {
    match passing {
        Passing::Registers(pieces) if pieces.is_empty() => ArgPlan::Pieces(Vec::new()),
        Passing::Registers(_) => match cur.take(INTS) {
            loc @ ArgLoc::Reg(_) => ArgPlan::Pieces(vec![(int_piece(layout.size), loc)]),
            ArgLoc::Stack {
                offset,
            } => ArgPlan::StackCopy {
                offset,
                size: layout.size as u32,
                align: 8,
            },
        },
        Passing::ByVal | Passing::Indirect => ArgPlan::Indirect {
            loc: cur.take(INTS),
            size: layout.size as u32,
            align: layout.align as u32,
        },
    }
}
