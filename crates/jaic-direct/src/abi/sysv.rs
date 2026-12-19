//! System V x86-64: the argument and result locations of the psABI (section 3.2.3).
//!
//! `SigPlan` has already classified every aggregate (eightbyte pieces in registers, or memory)
//! and checked that its pieces fit the registers left; this file hands out the registers and the
//! stack offsets. The rules it applies:
//!
//! - Integer-class eightbytes and scalars take `rdi, rsi, rdx, rcx, r8, r9` in order; SSE-class
//!   ones take `xmm0..xmm7`. The hidden result pointer, when there is one, takes `rdi` first.
//! - What does not fit goes to the stack in 8-byte slots, or at its alignment (at least 8) for a
//!   by-value copy. An aggregate never straddles registers and the stack.
//! - A result is in `rax:rdx` / `xmm0:xmm1` in the order of its eightbytes, or through the hidden
//!   pointer and then `rax`. An x87 `long double` result is `st(0)`: [`RetPlan::X87`].
//! - A variadic call sets `al` to the number of vector registers used.
//!
//! A `Conv::Jai` signature has only scalars and the same registers; results beyond `rax:rdx` and
//! `xmm0:xmm1` come back in 8-byte slots after the arguments, from `RetPlan::Scalars::spill`.
use jaic::abi::{ParamPlan, Passing, PieceTy as CPieceTy, RetPlan as CRet, SigPlan};
use jaic::ir::{AggLayout, Sig, Ty};

use super::{ArgLoc, ArgPlan, CallConv, CallPlan, Piece, PieceTy, RetPlan};
use crate::reg::{PReg, RegSet};

pub(super) struct SysV;

const INTS: [PReg; 6] = [
    PReg::int(7),
    PReg::int(6),
    PReg::int(2),
    PReg::int(1),
    PReg::int(8),
    PReg::int(9),
];

const RET_INTS: [PReg; 2] = [PReg::int(0), PReg::int(2)];
const RET_FLOATS: [PReg; 2] = [PReg::float(0), PReg::float(1)];
const VECTORS: usize = 8;

/// The registers handed out so far and the next free stack offset.
struct Cursor {
    ints: usize,
    vectors: usize,
    stack: u32,
}

impl Cursor {
    fn int(&mut self) -> ArgLoc {
        match INTS.get(self.ints) {
            Some(&r) => {
                self.ints += 1;
                ArgLoc::Reg(r)
            }
            None => self.slot(),
        }
    }

    fn vector(&mut self) -> ArgLoc {
        if self.vectors < VECTORS {
            self.vectors += 1;
            ArgLoc::Reg(PReg::float(self.vectors as u8 - 1))
        } else {
            self.slot()
        }
    }

    /// One 8-byte stack slot.
    fn slot(&mut self) -> ArgLoc {
        let offset = self.stack;

        self.stack += 8;

        ArgLoc::Stack {
            offset,
        }
    }

    /// Whether `ints` integer and `vectors` vector registers are all still free.
    fn fits(&self, ints: usize, vectors: usize) -> bool {
        self.ints + ints <= INTS.len() && self.vectors + vectors <= VECTORS
    }

    /// A memory copy of `size` bytes at `align`.
    fn copy(&mut self, size: u32, align: u32) -> ArgPlan {
        let align = align.max(8);
        let offset = self.stack.next_multiple_of(align);

        self.stack = offset + size.next_multiple_of(8);

        ArgPlan::StackCopy {
            offset,
            size,
            align,
        }
    }
}

/// The access width of eightbyte `piece` of an aggregate of `size` bytes, or `None` for a class
/// that is not passed in an `xmm` or general register here.
///
/// A packed pair of `f32` is moved as one `f64`. The last eightbyte of a 12-byte aggregate is
/// only 4 bytes of memory, so it gets a 4-byte access; remainders of 3, 5, 6 and 7 bytes keep the
/// full eightbyte (the lowering must not read or write past `size`).
fn piece_ty(ty: CPieceTy, offset: u64, size: u64) -> Option<PieceTy> {
    match ty {
        CPieceTy::F32 => Some(PieceTy::F32),
        CPieceTy::F64 | CPieceTy::V2F32 => Some(PieceTy::F64),
        CPieceTy::I64 => Some(match size.saturating_sub(offset) {
            1 => PieceTy::I8,
            2 => PieceTy::I16,
            4 => PieceTy::I32,
            _ => PieceTy::I64,
        }),
        // A binary128 is SSE and SSEUP: one `xmm` register.
        CPieceTy::F128 => Some(PieceTy::F128),
        CPieceTy::X87 | CPieceTy::Int(_) => None,
    }
}

/// The pieces of `layout` as register pieces, with each one's class: `true` for a vector
/// register. `None` if some piece cannot be in a register.
fn register_pieces(pieces: &[jaic::abi::Piece], layout: &AggLayout) -> Option<Vec<(Piece, bool)>> {
    pieces
        .iter()
        .map(|p| {
            let ty = piece_ty(p.ty, p.offset, layout.size)?;

            Some((
                Piece {
                    ty,
                    offset: p.offset as u32,
                },
                p.ty != CPieceTy::I64,
            ))
        })
        .collect()
}

fn clobbers() -> RegSet {
    let mut set = RegSet::EMPTY;

    for hw in [0, 1, 2, 6, 7, 8, 9, 10, 11] {
        set.insert(PReg::int(hw));
    }

    for hw in 0..16 {
        set.insert(PReg::float(hw));
    }

    set
}

fn ret_registers(layout: &AggLayout, pieces: &[jaic::abi::Piece]) -> RetPlan {
    let Some(parts) = register_pieces(pieces, layout) else {
        return RetPlan::X87;
    };
    let (mut i, mut f) = (0, 0);
    let mut out = Vec::with_capacity(parts.len());

    for (piece, vector) in parts {
        let list = if vector {
            (&RET_FLOATS, &mut f)
        } else {
            (&RET_INTS, &mut i)
        };

        out.push((piece, list.0[*list.1]));
        *list.1 += 1;
    }

    RetPlan::Pieces(out)
}

/// Scalar results: `rax:rdx` and `xmm0:xmm1`; what does not fit goes to the spill area, whose
/// offset is only known once the arguments are placed.
fn ret_scalars(returns: &[Ty]) -> (Vec<PReg>, usize) {
    let (mut i, mut f) = (0, 0);
    let mut in_regs = Vec::new();

    for &ty in returns {
        let (list, used) = if ty.is_float() {
            (&RET_FLOATS, &mut f)
        } else {
            (&RET_INTS, &mut i)
        };

        // Once one result goes to memory, so do the rest: they come back in order.
        let Some(&r) = list.get(*used) else {
            break;
        };

        in_regs.push(r);
        *used += 1;
    }

    let spilled = returns.len() - in_regs.len();

    (in_regs, spilled)
}

impl CallConv for SysV {
    fn plan(&self, sig: &Sig, plan: &SigPlan) -> CallPlan {
        let mut cur = Cursor {
            ints: 0,
            vectors: 0,
            stack: 0,
        };
        let mut ret_loc = None;
        let mut ret_pieces = None;
        let mut scalar_rets = None;

        match &plan.ret {
            CRet::Sret => {
                cur.ints = 1;
                ret_loc = Some(ArgLoc::Reg(INTS[0]));
            }
            CRet::Registers(layout, pieces) => ret_pieces = Some(ret_registers(layout, pieces)),
            CRet::Scalars(tys) => scalar_rets = Some(tys),
        }

        let mut args = Vec::with_capacity(plan.params.len());

        for param in &plan.params {
            args.push(match param {
                ParamPlan::Dropped => ArgPlan::Dropped,
                ParamPlan::Scalar(ty) => {
                    let loc = if ty.is_float() {
                        cur.vector()
                    } else {
                        cur.int()
                    };

                    ArgPlan::Scalar {
                        ty: *ty,
                        loc,
                    }
                }
                ParamPlan::Agg(layout, passing) => aggregate(&mut cur, layout, passing),
            });
        }

        let ret = if let Some(ret) = ret_pieces {
            ret
        } else if let Some(loc) = ret_loc {
            RetPlan::Sret {
                loc,
                returned_in: Some(RET_INTS[0]),
            }
        } else {
            let tys = scalar_rets.map_or(&[][..], |t| t.as_slice());
            let (in_regs, spilled) = ret_scalars(tys);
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
        };

        CallPlan {
            args,
            ret,
            stack_bytes: cur.stack.next_multiple_of(16),
            vector_count_in_al: sig.c_varargs.then_some(cur.vectors as u8),
            float_copies: Vec::new(),
            clobbers: clobbers(),
        }
    }

    fn stack_align(&self) -> u32 {
        16
    }
}

/// Where a by-value aggregate goes: its eightbytes in registers if all of them fit, else a copy.
fn aggregate(cur: &mut Cursor, layout: &AggLayout, passing: &Passing) -> ArgPlan {
    let memory = |cur: &mut Cursor| cur.copy(layout.size as u32, layout.align as u32);

    match passing {
        Passing::Registers(pieces) => {
            // An x87 `long double` is class MEMORY as an argument: a 16-byte aligned copy.
            let Some(parts) = register_pieces(pieces, layout) else {
                return memory(cur);
            };
            let vectors = parts.iter().filter(|p| p.1).count();

            if !cur.fits(parts.len() - vectors, vectors) {
                return memory(cur);
            }

            ArgPlan::Pieces(
                parts
                    .into_iter()
                    .map(|(piece, vector)| {
                        (
                            piece,
                            if vector {
                                cur.vector()
                            } else {
                                cur.int()
                            },
                        )
                    })
                    .collect(),
            )
        }
        Passing::ByVal => memory(cur),
        Passing::Indirect => {
            let loc = cur.int();

            ArgPlan::Indirect {
                loc,
                size: layout.size as u32,
                align: layout.align as u32,
            }
        }
    }
}
