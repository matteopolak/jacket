//! WebAssembly: the parameters and results of the C ABI of the WebAssembly tool conventions
//! ("BasicCABI"): every scalar is one wasm value, so a plan has no registers.
//!
//! - Wasm parameter `k` (counting the hidden pointer, not the dropped out-pointer) is
//!   [`ArgLoc::Stack`] with `offset == 8 * k`: a position in the wasm signature, not memory, so
//!   `stack_bytes` is 0 and nothing is ever copied into an argument area.
//! - A scalar is that one value. An aggregate with exactly one scalar member of 8 bytes, `f32` or
//!   `f64` (`SigPlan`'s classification) is that scalar: [`ArgPlan::Pieces`] with one piece at
//!   offset 0. Any other aggregate is the address of a caller copy, [`ArgPlan::Indirect`]. An
//!   aggregate with no bytes takes no parameter.
//! - A single scalar result is the wasm result value. Its register stands for that value: `int(0)`
//!   for an integer, `float(0)` for a float. More results than one (a `Conv::Jai` signature) come
//!   back through a hidden pointer, wasm parameter 0, in 8-byte slots in result order after the
//!   first: `RetPlan::Scalars::spill` is that parameter. A C aggregate result in one scalar is
//!   `RetPlan::Pieces`, again in `int(0)`/`float(0)`; any other goes through the hidden pointer
//!   (parameter 0, nothing returned): `RetPlan::Sret`.
//!
//! C variadic signatures (the extra arguments in a buffer whose address is one more parameter)
//! are not planned here: the plan treats every argument as positional, and the lowering refuses
//! such a signature.
use jaic::abi::{ParamPlan, Passing, PieceTy as CPieceTy, RetPlan as CRet, SigPlan};
use jaic::ir::{AggLayout, Sig};

use super::{ArgLoc, ArgPlan, CallConv, CallPlan, Piece, PieceTy, RetPlan};
use crate::reg::{PReg, RegSet};

pub(super) struct Wasm;

/// The register that stands for "the wasm result value" of a result of class `float`.
fn value(float: bool) -> PReg {
    if float {
        PReg::float(0)
    } else {
        PReg::int(0)
    }
}

/// Wasm parameter `k`.
fn param(k: u32) -> ArgLoc {
    ArgLoc::Stack {
        offset: 8 * k,
    }
}

fn piece(ty: CPieceTy) -> Piece {
    Piece {
        ty: match ty {
            CPieceTy::F32 => PieceTy::F32,
            CPieceTy::F64 => PieceTy::F64,
            _ => PieceTy::I64,
        },
        offset: 0,
    }
}

impl CallConv for Wasm {
    fn plan(&self, _sig: &Sig, plan: &SigPlan) -> CallPlan {
        // Which results go through memory: the C aggregate, or the Jai results after the first.
        let hidden = match &plan.ret {
            CRet::Sret => true,
            CRet::Scalars(tys) => tys.len() > 1,
            CRet::Registers(..) => false,
        };
        let mut next = u32::from(hidden);
        let mut args = Vec::with_capacity(plan.params.len());

        for p in &plan.params {
            args.push(match p {
                ParamPlan::Dropped => ArgPlan::Dropped,
                ParamPlan::Scalar(ty) => {
                    next += 1;

                    ArgPlan::Scalar {
                        ty: *ty,
                        loc: param(next - 1),
                    }
                }
                ParamPlan::Agg(layout, passing) => aggregate(&mut next, layout, passing),
            });
        }

        let ret = match &plan.ret {
            CRet::Sret => RetPlan::Sret {
                loc: param(0),
                returned_in: None,
            },
            CRet::Registers(_, pieces) => RetPlan::Pieces(
                pieces
                    .iter()
                    .map(|p| {
                        (
                            piece(p.ty),
                            value(matches!(p.ty, CPieceTy::F32 | CPieceTy::F64)),
                        )
                    })
                    .collect(),
            ),
            CRet::Scalars(tys) => RetPlan::Scalars {
                in_regs: tys
                    .first()
                    .map(|t| value(t.is_float()))
                    .into_iter()
                    .collect(),
                spill: hidden.then(|| param(0)),
            },
        };

        CallPlan {
            args,
            ret,
            stack_bytes: 0,
            vector_count_in_al: None,
            float_copies: Vec::new(),
            clobbers: RegSet::EMPTY,
        }
    }

    fn stack_align(&self) -> u32 {
        16
    }
}

/// A by-value aggregate: its one scalar, or the address of a caller copy.
fn aggregate(next: &mut u32, layout: &AggLayout, passing: &Passing) -> ArgPlan {
    match passing {
        Passing::Registers(pieces) if pieces.is_empty() => ArgPlan::Pieces(Vec::new()),
        Passing::Registers(pieces) => {
            *next += 1;

            ArgPlan::Pieces(
                pieces
                    .iter()
                    .map(|p| (piece(p.ty), param(*next - 1)))
                    .collect(),
            )
        }
        Passing::ByVal | Passing::Indirect => {
            *next += 1;

            ArgPlan::Indirect {
                loc: param(*next - 1),
                size: layout.size as u32,
                align: layout.align as u32,
            }
        }
    }
}
