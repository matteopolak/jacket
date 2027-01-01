//! Which arm64 instruction each IR operation is. Only what is not a one-to-one choice is written
//! out as code: division, shifts and rotates at narrow widths, conversions.
use jaic::ir::{BinOp, CmpOp, UnOp};
use jaic_asm::a64::{AddSubOp, BitmaskOp, Cond, FArith, LogicOp, ShiftOp};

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
    Divide {
        signed: bool,
        rem: bool,
    },
    /// `lsl`, `lsr` or `asr`.
    Shift(ShiftOp),
    Rotate {
        left: bool,
    },
    Float(FArith),
}

const fn divide(signed: bool, rem: bool) -> Bin {
    Bin::Divide {
        signed,
        rem,
    }
}

pub(super) const fn bin(op: BinOp) -> Bin {
    match op {
        BinOp::Add => Bin::AddSub(AddSubOp::Add),
        BinOp::Sub => Bin::AddSub(AddSubOp::Sub),
        BinOp::And => Bin::Logic(LogicOp::And, BitmaskOp::And),
        BinOp::Or => Bin::Logic(LogicOp::Orr, BitmaskOp::Orr),
        BinOp::Xor => Bin::Logic(LogicOp::Eor, BitmaskOp::Eor),
        BinOp::Mul => Bin::Mul,
        BinOp::SDiv => divide(true, false),
        BinOp::UDiv => divide(false, false),
        BinOp::SRem => divide(true, true),
        BinOp::URem => divide(false, true),
        BinOp::Shl => Bin::Shift(ShiftOp::Lsl),
        BinOp::LShr => Bin::Shift(ShiftOp::Lsr),
        BinOp::AShr => Bin::Shift(ShiftOp::Asr),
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
