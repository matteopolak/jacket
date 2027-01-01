//! Which arm64 instruction each IR operation is. Only what is not a one-to-one choice is written
//! out as code: division, shifts and rotates at narrow widths, conversions.
use jaic::ir::{BinOp, CmpOp, MathOp, UnOp};
use jaic_asm::a64::{AddSubOp, BitmaskOp, Cond, FArith, FloatUnary, LogicOp, Rint, ShiftOp};

use crate::select::Divide;
use crate::symbols::Helper;

/// A shift by an amount that may be the width or more.
#[derive(Clone, Copy)]
pub(super) enum Shift {
    Left,
    Right,
    /// Keeps the sign.
    Arithmetic,
}

impl Shift {
    /// The register instruction, which takes the amount modulo the register's width.
    pub(super) const fn instruction(self) -> ShiftOp {
        match self {
            Shift::Left => ShiftOp::Lsl,
            Shift::Right => ShiftOp::Lsr,
            Shift::Arithmetic => ShiftOp::Asr,
        }
    }
}

/// How a binary operation is done.
#[derive(Clone, Copy)]
pub(super) enum Bin {
    /// `add` or `sub`, of a register or a 12-bit immediate.
    AddSub(AddSubOp),
    /// A bitwise operation, of a register or a bitmask immediate.
    Logic(LogicOp, BitmaskOp),
    /// `madd` with nothing added.
    Mul,
    /// `sdiv` or `udiv`, and `msub` for the remainder.
    Divide(Divide),
    Shift(Shift),
    Rotate {
        left: bool,
    },
    Float(FArith),
}

pub(super) const fn bin(op: BinOp) -> Bin {
    match op {
        BinOp::Add => Bin::AddSub(AddSubOp::Add),
        BinOp::Sub => Bin::AddSub(AddSubOp::Sub),
        BinOp::And => Bin::Logic(LogicOp::And, BitmaskOp::And),
        BinOp::Or => Bin::Logic(LogicOp::Orr, BitmaskOp::Orr),
        BinOp::Xor => Bin::Logic(LogicOp::Eor, BitmaskOp::Eor),
        BinOp::Mul => Bin::Mul,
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
        BinOp::Shl => Bin::Shift(Shift::Left),
        BinOp::LShr => Bin::Shift(Shift::Right),
        BinOp::AShr => Bin::Shift(Shift::Arithmetic),
        BinOp::Rotl => Bin::Rotate {
            left: true,
        },
        BinOp::Rotr => Bin::Rotate {
            left: false,
        },
        BinOp::FAdd => Bin::Float(FArith::Add),
        BinOp::FSub => Bin::Float(FArith::Sub),
        BinOp::FMul => Bin::Float(FArith::Mul),
        BinOp::FDiv => Bin::Float(FArith::Div),
    }
}

/// How an integer unary operation is done: an operation of the zero register and the operand.
#[derive(Clone, Copy)]
pub(super) enum Un {
    FromZero(AddSubOp),
    WithZero(LogicOp),
    /// `fneg`.
    FloatNeg,
}

pub(super) const fn unary(op: UnOp) -> Un {
    match op {
        UnOp::Neg => Un::FromZero(AddSubOp::Subs),
        UnOp::Not => Un::WithZero(LogicOp::Orn),
        UnOp::FNeg => Un::FloatNeg,
    }
}

/// The condition that holds after `cmp` (integers) or `fcmp` (floats) when `op` does.
pub(super) const fn cond(op: CmpOp) -> Cond {
    match op {
        CmpOp::Eq | CmpOp::FEq => Cond::Eq,
        CmpOp::Ne | CmpOp::FNe => Cond::Ne,
        CmpOp::SLt => Cond::Lt,
        CmpOp::SLe => Cond::Le,
        CmpOp::SGt => Cond::Gt,
        CmpOp::SGe => Cond::Ge,
        CmpOp::ULt => Cond::Lo,
        CmpOp::ULe => Cond::Ls,
        CmpOp::UGt => Cond::Hi,
        CmpOp::UGe => Cond::Hs,
        // After `fcmp`, these are false when either operand is NaN.
        CmpOp::FLt => Cond::Mi,
        CmpOp::FLe => Cond::Ls,
        CmpOp::FGt => Cond::Gt,
        CmpOp::FGe => Cond::Ge,
    }
}

/// How a float math function is done.
#[derive(Clone, Copy)]
pub(super) enum Math {
    /// One instruction of the operand.
    Unary(FloatUnary),
    /// One instruction of three operands, `fmadd`.
    FusedMultiplyAdd,
    /// A library call: the function for `f64`, and for `f32`.
    Call(Helper, Helper),
}

const fn round(mode: Rint) -> Math {
    Math::Unary(FloatUnary::Round(mode))
}

pub(super) const fn math(op: MathOp) -> Math {
    match op {
        MathOp::Sqrt => Math::Unary(FloatUnary::Sqrt),
        MathOp::Abs => Math::Unary(FloatUnary::Abs),
        MathOp::Floor => round(Rint::M),
        MathOp::Ceil => round(Rint::P),
        MathOp::Trunc => round(Rint::Z),
        MathOp::RoundAway => round(Rint::A),
        // Ties to even in the default rounding mode.
        MathOp::RoundEven => round(Rint::N),
        MathOp::Fma => Math::FusedMultiplyAdd,
        MathOp::Sin => Math::Call(Helper::Sin, Helper::SinF),
        MathOp::Cos => Math::Call(Helper::Cos, Helper::CosF),
    }
}
