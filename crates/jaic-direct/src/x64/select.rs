//! Which x86-64 instruction each IR operation is. Only what is not a one-to-one choice is
//! written out as code ([`super::ops`]): division, shifts by a register, conversions.
use jaic::ir::{BinOp, CmpOp, UnOp};
use jaic_asm::x64::{Alu, Cond, FArith, Shift, UnaryOp};

use crate::select::Divide;

/// An integer instruction `op dst, src`, which also takes an immediate.
#[derive(Clone, Copy)]
pub(super) enum IntOp {
    Alu(Alu),
    /// `imul`, its two-operand or immediate form.
    Mul,
}

const fn alu(op: Alu) -> Bin {
    Bin::Int(IntOp::Alu(op))
}

/// How a binary operation is done.
#[derive(Clone, Copy)]
pub(super) enum Bin {
    /// A two-operand integer instruction.
    Int(IntOp),
    Divide(Divide),
    /// By a constant or by `cl`.
    Shift(Shift),
    /// A scalar SSE instruction.
    Float(FArith),
}

pub(super) const fn bin(op: BinOp) -> Bin {
    match op {
        BinOp::Add => alu(Alu::Add),
        BinOp::Sub => alu(Alu::Sub),
        BinOp::And => alu(Alu::And),
        BinOp::Or => alu(Alu::Or),
        BinOp::Xor => alu(Alu::Xor),
        BinOp::Mul => Bin::Int(IntOp::Mul),
        BinOp::SDiv => Bin::Divide(Divide {
            signed: true,
            rem: false,
        }),
        BinOp::UDiv => Bin::Divide(Divide {
            signed: false,
            rem: false,
        }),
        BinOp::SRem => Bin::Divide(Divide {
            signed: true,
            rem: true,
        }),
        BinOp::URem => Bin::Divide(Divide {
            signed: false,
            rem: true,
        }),
        BinOp::Shl => Bin::Shift(Shift::Shl),
        BinOp::LShr => Bin::Shift(Shift::Shr),
        BinOp::AShr => Bin::Shift(Shift::Sar),
        BinOp::Rotl => Bin::Shift(Shift::Rol),
        BinOp::Rotr => Bin::Shift(Shift::Ror),
        BinOp::FAdd => Bin::Float(FArith::Add),
        BinOp::FSub => Bin::Float(FArith::Sub),
        BinOp::FMul => Bin::Float(FArith::Mul),
        BinOp::FDiv => Bin::Float(FArith::Div),
    }
}

/// The instruction of an integer unary operation; `None` for float negation, which flips the
/// sign bit.
pub(super) const fn unary(op: UnOp) -> Option<UnaryOp> {
    match op {
        UnOp::Neg => Some(UnaryOp::Neg),
        UnOp::Not => Some(UnaryOp::Not),
        UnOp::FNeg => None,
    }
}

/// How the flags are read after a compare.
#[derive(Clone, Copy)]
pub(super) enum Compare {
    /// `cmp a, b`; the condition holds.
    Int(Cond),
    /// `ucomis`, of `b, a` when `swap`. With `also`, a second condition is combined into the
    /// first by the operation given.
    Float {
        swap: bool,
        cond: Cond,
        also: Option<(Cond, Alu)>,
    },
}

const fn float(swap: bool, cond: Cond) -> Compare {
    Compare::Float {
        swap,
        cond,
        also: None,
    }
}

/// Unordered operands set ZF, PF and CF, so "above" and "above or equal" are false for a NaN;
/// `==` and `!=` read the parity flag as well.
pub(super) const fn compare(op: CmpOp) -> Compare {
    match op {
        CmpOp::Eq => Compare::Int(Cond::E),
        CmpOp::Ne => Compare::Int(Cond::Ne),
        CmpOp::SLt => Compare::Int(Cond::L),
        CmpOp::SLe => Compare::Int(Cond::Le),
        CmpOp::SGt => Compare::Int(Cond::G),
        CmpOp::SGe => Compare::Int(Cond::Ge),
        CmpOp::ULt => Compare::Int(Cond::B),
        CmpOp::ULe => Compare::Int(Cond::Be),
        CmpOp::UGt => Compare::Int(Cond::A),
        CmpOp::UGe => Compare::Int(Cond::Ae),
        CmpOp::FEq => Compare::Float {
            swap: false,
            cond: Cond::E,
            also: Some((Cond::Np, Alu::And)),
        },
        CmpOp::FNe => Compare::Float {
            swap: false,
            cond: Cond::Ne,
            also: Some((Cond::P, Alu::Or)),
        },
        CmpOp::FLt => float(true, Cond::A),
        CmpOp::FLe => float(true, Cond::Ae),
        CmpOp::FGt => float(false, Cond::A),
        CmpOp::FGe => float(false, Cond::Ae),
    }
}
