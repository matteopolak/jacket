//! AAPCS64 and its Apple and Windows variants: the argument and result locations of the Procedure
//! Call Standard for the Arm 64-bit Architecture (section 6.8 "Parameter Passing", stages A to C,
//! and section 6.9 "Result Return").
//!
//! `SigPlan` has already classified every aggregate (a homogeneous float aggregate as float
//! pieces, another aggregate of at most 16 bytes as 64-bit integer pieces, a larger one as a caller
//! copy whose address is passed); this file hands out the registers and the stack offsets. The
//! rules it applies:
//!
//! - Integers and pointers take `x0..x7`, floats `v0..v7`, each class counted on its own. The
//!   hidden result pointer takes `x8` and no argument register; with Windows' non-POD C++ rule
//!   (`SigPlan::forced_sret`) it is passed `inreg` instead: `x0`, or `x1` after `this`, and the
//!   callee returns it in `x0`.
//! - An aggregate is all in registers or all on the stack. When it does not fit, the register
//!   counter of its class is set to 8 (rules C.3 and C.13), so no later argument of that class
//!   uses a register. A 16-byte aligned integer aggregate starts at an even `x` register (C.10);
//!   Apple does not do that.
//! - Stack arguments take 8-byte slots (16-byte aligned for a 16-byte aligned aggregate, except
//!   one holding floats on Apple and Windows: `aligns_stack_16`).
//!   Apple packs them at natural size and alignment instead: a scalar takes its size, an
//!   aggregate its size rounded up to its alignment (at least 8), and a homogeneous float
//!   aggregate its exact size at its members' alignment. A `Conv::Jai` signature's scalars are packed
//!   too, as LLVM passes them.
//! - Apple passes every variadic argument on the stack in an 8-byte slot (16 for a 16-byte
//!   aligned aggregate).
//! - Windows passes every argument of a variadic signature, the fixed ones too, as if on a stack
//!   whose first 64 bytes are `x0..x7`, so an aggregate may start in `x7` and end on the real
//!   stack. A float scalar there is an `ArgPlan::Scalar` whose location is an integer register:
//!   the lowering moves its bits.
//! - A result is in `x0:x1` or `v0:v3` (a homogeneous float aggregate gets one register per
//!   member), or through the hidden pointer. A `Conv::Jai` signature has only scalars and the
//!   same registers; results beyond `x0:x1` and `v0:v1` come back in 8-byte slots after the
//!   arguments, from `RetPlan::Scalars::spill`.
//!
//! A binary128 `long double` (Linux) is a float piece of its own (`PieceTy::F128`): one `q`
//! register per member, 16-byte aligned on the stack (rule C.2 for a homogeneous aggregate of
//! quad-precision members).
use jaic::abi::{
    Arch, ParamPlan, Passing, PieceTy as CPieceTy, RetPlan as CRet, SigPlan, aligns_stack_16,
    is_int_quad,
};
use jaic::ir::{AggLayout, Sig, Ty};

use super::{ArgLoc, ArgPlan, CallConv, CallPlan, Piece, PieceTy, RetPlan};
use crate::reg::{PReg, RegSet};

/// Which flavour of AAPCS64.
pub(super) struct Aapcs64 {
    apple: bool,
    windows: bool,
}

const LINUX: Aapcs64 = Aapcs64 {
    apple: false,
    windows: false,
};

const APPLE: Aapcs64 = Aapcs64 {
    apple: true,
    windows: false,
};

const WINDOWS: Aapcs64 = Aapcs64 {
    apple: false,
    windows: true,
};

/// The convention of `arch` (an arm64 one); `apple` selects the Apple variant.
pub(super) fn select(arch: Arch, apple: bool) -> &'static Aapcs64 {
    if arch == Arch::Win64Arm {
        &WINDOWS
    } else if apple {
        &APPLE
    } else {
        &LINUX
    }
}

const REGS: usize = 8;
/// The register of the hidden result pointer.
const HIDDEN: PReg = PReg::int(8);
const RET_INTS: [PReg; 2] = [PReg::int(0), PReg::int(1)];

const RET_FLOATS: [PReg; 4] = [
    PReg::float(0),
    PReg::float(1),
    PReg::float(2),
    PReg::float(3),
];

/// The registers handed out so far and the next free stack offset.
struct Cursor {
    ints: usize,
    vectors: usize,
    stack: u32,
}

impl Cursor {
    fn int(&mut self) -> Option<ArgLoc> {
        (self.ints < REGS).then(|| {
            self.ints += 1;
            ArgLoc::Reg(PReg::int(self.ints as u8 - 1))
        })
    }

    fn vector(&mut self) -> Option<ArgLoc> {
        (self.vectors < REGS).then(|| {
            self.vectors += 1;
            ArgLoc::Reg(PReg::float(self.vectors as u8 - 1))
        })
    }

    /// `size` bytes of stack at `align`; returns the offset.
    fn place(&mut self, size: u32, align: u32) -> u32 {
        let offset = self.stack.next_multiple_of(align);

        self.stack = offset + size;

        offset
    }

    fn slot(&mut self, size: u32, align: u32) -> ArgLoc {
        ArgLoc::Stack {
            offset: self.place(size, align),
        }
    }
}

/// The size and alignment of a scalar in memory.
fn natural(ty: Ty) -> (u32, u32) {
    match ty {
        Ty::I8 => (1, 1),
        Ty::I16 => (2, 2),
        Ty::I32 | Ty::F32 => (4, 4),
        Ty::I64 | Ty::Ptr | Ty::F64 => (8, 8),
        Ty::F80 | Ty::F128 => (16, 16),
    }
}

/// The access width of piece `ty` at `offset` of an aggregate of `size` bytes, or `None` for a
/// piece no register of this machine holds. The last integer piece of a 9, 10 or 12-byte
/// aggregate gets a 1, 2 or 4-byte access; remainders of 3, 5, 6 and 7 bytes keep the full
/// eightbyte (the lowering must not read or write past `size`).
fn piece_ty(ty: CPieceTy, offset: u64, size: u64) -> Option<PieceTy> {
    match ty {
        CPieceTy::F32 => Some(PieceTy::F32),
        CPieceTy::F64 => Some(PieceTy::F64),
        CPieceTy::I64 => Some(match size.saturating_sub(offset) {
            1 => PieceTy::I8,
            2 => PieceTy::I16,
            4 => PieceTy::I32,
            _ => PieceTy::I64,
        }),
        CPieceTy::F128 => Some(PieceTy::F128),
        CPieceTy::V2F32 | CPieceTy::X87 | CPieceTy::Int(_) => None,
    }
}

/// The pieces of `layout` as register pieces, with whether they are float ones. `None` if some
/// piece cannot be in a register.
fn register_pieces(pieces: &[jaic::abi::Piece], layout: &AggLayout) -> Option<(Vec<Piece>, bool)> {
    let parts: Option<Vec<Piece>> = pieces
        .iter()
        .map(|p| {
            Some(Piece {
                ty: piece_ty(p.ty, p.offset, layout.size)?,
                offset: p.offset as u32,
            })
        })
        .collect();
    let float = pieces
        .first()
        .is_some_and(|p| matches!(p.ty, CPieceTy::F32 | CPieceTy::F64 | CPieceTy::F128));

    Some((parts?, float))
}

fn clobbers() -> RegSet {
    let mut set = RegSet::EMPTY;

    for hw in 0..18 {
        set.insert(PReg::int(hw));
    }

    for hw in (0..8).chain(16..32) {
        set.insert(PReg::float(hw));
    }

    set
}

fn ret_registers(layout: &AggLayout, pieces: &[jaic::abi::Piece]) -> RetPlan {
    let Some((parts, float)) = register_pieces(pieces, layout) else {
        return RetPlan::X87;
    };
    let list = if float {
        &RET_FLOATS[..]
    } else {
        &RET_INTS[..]
    };

    RetPlan::Pieces(parts.into_iter().zip(list.iter().copied()).collect())
}

/// Scalar results: `x0:x1` and `v0:v1`; once one goes to memory, so do the rest.
fn ret_scalars(returns: &[Ty]) -> (Vec<PReg>, usize) {
    let (mut i, mut f) = (0, 0);
    let mut in_regs = Vec::new();

    for &ty in returns {
        let (list, used) = if ty.is_float() {
            (&RET_FLOATS[..2], &mut f)
        } else {
            (&RET_INTS[..], &mut i)
        };
        let Some(&r) = list.get(*used) else {
            break;
        };

        in_regs.push(r);
        *used += 1;
    }

    let spilled = returns.len() - in_regs.len();

    (in_regs, spilled)
}

/// What differs between the arguments of one signature.
struct Mode {
    /// Apple's packed stack layout.
    packed: bool,
    /// Windows' variadic rule: integer registers only, then the stack, an aggregate across both
    /// where it falls so.
    int_only: bool,
}

impl Aapcs64 {
    /// A scalar argument.
    fn scalar(&self, cur: &mut Cursor, ty: Ty, mode: &Mode, on_stack: bool) -> ArgLoc {
        if !on_stack {
            let reg = if ty.is_float() && !mode.int_only {
                cur.vector()
            } else {
                cur.int()
            };

            if let Some(reg) = reg {
                return reg;
            }
        }

        let (size, align) = if mode.packed && !on_stack {
            natural(ty)
        } else {
            let (_, align) = natural(ty);

            (align.max(8), align.max(8))
        };

        cur.slot(size, align)
    }

    /// The architecture as `jaic::abi` names it.
    fn arch(&self) -> Arch {
        if self.windows {
            Arch::Win64Arm
        } else {
            Arch::Aarch64
        }
    }

    /// A by-value aggregate of `pieces` copied to the stack. `hfa`: it is a homogeneous float
    /// aggregate.
    fn memory(
        &self,
        cur: &mut Cursor,
        layout: &AggLayout,
        pieces: &[jaic::abi::Piece],
        hfa: bool,
        on_stack: bool,
    ) -> ArgPlan {
        let size = layout.size as u32;
        let own = (layout.align as u32).clamp(1, 16);
        let wide = aligns_stack_16(self.arch(), self.apple, layout, pieces);
        let (align, used) = if self.apple && !on_stack {
            if hfa {
                // Apple passes it as an array of its members: it takes their alignment, whether
                // the struct is packed or aligned further.
                let align = layout.fields.first().map_or(own, |&(_, ty)| natural(ty).1);

                (align, size)
            } else {
                let align = own.max(8);

                (align, size.next_multiple_of(align))
            }
        } else {
            let align = if wide {
                16
            } else {
                8
            };

            (align, size.next_multiple_of(8))
        };
        let offset = cur.place(used, align);

        ArgPlan::StackCopy {
            offset,
            size,
            align,
        }
    }

    /// A by-value aggregate. `on_stack`: Apple's variadic rule.
    fn aggregate(
        &self,
        cur: &mut Cursor,
        layout: &AggLayout,
        passing: &Passing,
        mode: &Mode,
        on_stack: bool,
    ) -> ArgPlan {
        let pieces = match passing {
            Passing::Registers(pieces) => pieces,
            Passing::ByVal => return self.memory(cur, layout, &[], false, on_stack),
            Passing::Indirect => {
                let loc = if on_stack {
                    None
                } else {
                    cur.int()
                }
                .unwrap_or_else(|| cur.slot(8, 8));

                return ArgPlan::Indirect {
                    loc,
                    size: layout.size as u32,
                    align: layout.align as u32,
                };
            }
        };
        let Some((parts, float)) = register_pieces(pieces, layout) else {
            return self.memory(cur, layout, pieces, true, on_stack);
        };

        if on_stack {
            return self.memory(cur, layout, pieces, float, true);
        }

        if float {
            if cur.vectors + parts.len() > REGS {
                cur.vectors = REGS;

                return self.memory(cur, layout, pieces, true, false);
            }

            return ArgPlan::Pieces(
                parts
                    .into_iter()
                    .map(|p| (p, cur.vector().expect("counted above")))
                    .collect(),
            );
        }

        // C.10: a 16-byte aligned aggregate starts at an even register.
        if !self.apple && is_int_quad(self.arch(), self.apple, layout, pieces) && cur.ints % 2 == 1
        {
            cur.ints += 1;
        }

        let left = REGS - cur.ints;

        if parts.len() > left && !(mode.int_only && left > 0) {
            cur.ints = REGS;

            return self.memory(cur, layout, pieces, false, false);
        }

        ArgPlan::Pieces(
            parts
                .into_iter()
                .map(|p| (p, cur.int().unwrap_or_else(|| cur.slot(8, 8))))
                .collect(),
        )
    }
}

impl CallConv for Aapcs64 {
    fn plan(&self, _: &Sig, plan: &SigPlan) -> CallPlan {
        let mode = Mode {
            packed: self.apple,
            int_only: self.windows && plan.variadic,
        };
        let mut cur = Cursor {
            ints: 0,
            vectors: 0,
            stack: 0,
        };
        let hidden = matches!(plan.ret, CRet::Sret);
        // Windows passes the pointer of a non-POD C++ result as an ordinary first argument.
        let inreg = hidden && self.windows && plan.forced_sret;
        let mut ret_loc = (hidden && !inreg).then_some(ArgLoc::Reg(HIDDEN));
        let mut after_this = inreg && plan.ret_after_this;

        if inreg && !after_this {
            ret_loc = cur.int();
        }

        let mut args = Vec::with_capacity(plan.params.len());

        for (i, param) in plan.params.iter().enumerate() {
            let on_stack = self.apple && plan.is_variadic_arg(i);

            args.push(match param {
                ParamPlan::Dropped => ArgPlan::Dropped,
                ParamPlan::Scalar(ty) => ArgPlan::Scalar {
                    ty: *ty,
                    loc: self.scalar(&mut cur, *ty, &mode, on_stack),
                },
                ParamPlan::Agg(layout, passing) => {
                    self.aggregate(&mut cur, layout, passing, &mode, on_stack)
                }
            });

            if after_this && !matches!(param, ParamPlan::Dropped) {
                after_this = false;
                ret_loc = cur.int();
            }
        }

        if after_this {
            ret_loc = cur.int();
        }

        let ret = match &plan.ret {
            CRet::Registers(layout, pieces) => ret_registers(layout, pieces),
            CRet::Sret => RetPlan::Sret {
                loc: ret_loc.unwrap_or(ArgLoc::Reg(HIDDEN)),
                returned_in: inreg.then_some(RET_INTS[0]),
            },
            CRet::Scalars(tys) => {
                let (in_regs, spilled) = ret_scalars(tys);
                let spill = (spilled > 0).then(|| {
                    let offset = cur.place(8 * spilled as u32, 8);

                    ArgLoc::Stack {
                        offset,
                    }
                });

                RetPlan::Scalars {
                    in_regs,
                    spill,
                }
            }
        };

        CallPlan {
            args,
            ret,
            stack_bytes: cur.stack.next_multiple_of(16),
            vector_count_in_al: None,
            float_copies: Vec::new(),
            clobbers: clobbers(),
        }
    }

    fn stack_align(&self) -> u32 {
        16
    }
}
