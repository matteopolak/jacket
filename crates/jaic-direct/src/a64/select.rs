//! Which arm64 instruction each IR operation is. Only what is not a one-to-one choice is written
//! out as code: division, shifts and rotates at narrow widths, conversions.
use jaic::ir::{
    AtomicOp, BinOp, CmpOp, LaneKind, LaneOp, LaneSpec, MathOp, ORDER_ACQ_REL, ORDER_ACQUIRE,
    ORDER_RELEASE, ORDER_SEQ_CST, Ty, UnOp,
};
use jaic_asm::a64::{
    AddSubOp, BitmaskOp, Cond, FArith, FloatUnary, LogicOp, Neon, Rint, ShiftOp, Size,
};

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

/// How one piece of an element-wise vector operation is done: `x = x op y`.
#[derive(Clone, Copy)]
pub(super) enum Lanes {
    /// `y`, the broadcast scalar, copied.
    Splat,
    /// One instruction.
    One(Neon),
    /// One instruction of the operands the other way round: there is no `<` or `<=`.
    Swapped(Neon),
    /// A sequence: the equality compare, then `not`.
    NotEqual(Neon),
    /// `mvn`.
    Not,
    /// A sequence: `x` where `x > y` (or, `swapped`, where `y > x`), else `y`, through `bsl`.
    Pick {
        greater: Neon,
        swapped: bool,
    },
    /// A sequence: there is no 64-bit `mul`, so each lane goes through the general registers.
    MultiplyQwords,
    /// A reduction or `to_bits`: no [`Inst::Vector`](jaic::ir::Inst::Vector) has one.
    NotElementwise,
}

/// `>` and `>=` for a lane type, and equality.
const fn compares(kind: LaneKind) -> (Neon, Neon, Neon) {
    match kind {
        LaneKind::Float => (Neon::FCmGt, Neon::FCmGe, Neon::FCmEq),
        LaneKind::Signed => (Neon::CmGt, Neon::CmGe, Neon::CmEq),
        LaneKind::Unsigned => (Neon::CmHi, Neon::CmHs, Neon::CmEq),
    }
}

pub(super) const fn lanes(spec: LaneSpec) -> Lanes {
    let floating = matches!(spec.kind, LaneKind::Float);
    let signed = matches!(spec.kind, LaneKind::Signed);
    let (gt, ge, eq) = compares(spec.kind);
    // Floats and 64-bit integers pick `min` and `max` by a comparison, as `a < b ? a : b`.
    let compared = floating || spec.size == 8;

    match spec.op {
        LaneOp::Splat => Lanes::Splat,
        LaneOp::Add if floating => Lanes::One(Neon::FAdd),
        LaneOp::Add => Lanes::One(Neon::Add),
        LaneOp::Sub if floating => Lanes::One(Neon::FSub),
        LaneOp::Sub => Lanes::One(Neon::Sub),
        LaneOp::Mul if floating => Lanes::One(Neon::FMul),
        LaneOp::Mul if spec.size == 8 => Lanes::MultiplyQwords,
        LaneOp::Mul => Lanes::One(Neon::Mul),
        LaneOp::And => Lanes::One(Neon::And),
        LaneOp::Or => Lanes::One(Neon::Orr),
        LaneOp::Xor => Lanes::One(Neon::Eor),
        LaneOp::Not => Lanes::Not,
        LaneOp::Min if compared => Lanes::Pick {
            greater: gt,
            swapped: true,
        },
        LaneOp::Max if compared => Lanes::Pick {
            greater: gt,
            swapped: false,
        },
        LaneOp::Min if signed => Lanes::One(Neon::SMin),
        LaneOp::Min => Lanes::One(Neon::UMin),
        LaneOp::Max if signed => Lanes::One(Neon::SMax),
        LaneOp::Max => Lanes::One(Neon::UMax),
        LaneOp::Eq => Lanes::One(eq),
        LaneOp::Ne => Lanes::NotEqual(eq),
        LaneOp::Gt => Lanes::One(gt),
        LaneOp::Ge => Lanes::One(ge),
        LaneOp::Lt => Lanes::Swapped(gt),
        LaneOp::Le => Lanes::Swapped(ge),
        LaneOp::ToBits | LaneOp::ReduceOr | LaneOp::ReduceAnd => Lanes::NotElementwise,
    }
}

/// The load of an atomic access: `ldr` and `ldxr`, or their acquiring forms `ldar` and `ldaxr`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Load {
    Plain,
    Acquire,
}

/// Its store: `str` and `stxr`, or `stlr` and `stlxr`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Store {
    Plain,
    Release,
}

/// What a memory order asks of the load and of the store. A load or store uses one of the two,
/// an exclusive pair both.
pub(super) const fn order(order: u8) -> (Load, Store) {
    match order {
        ORDER_ACQUIRE => (Load::Acquire, Store::Plain),
        ORDER_RELEASE => (Load::Plain, Store::Release),
        // `ldar` and `stlr` are also sequentially consistent with each other.
        ORDER_ACQ_REL | ORDER_SEQ_CST => (Load::Acquire, Store::Release),
        // `ORDER_RELAXED`.
        _ => (Load::Plain, Store::Plain),
    }
}

/// A compare-exchange loads once for both outcomes, so it acquires if either order does; it
/// stores only on success.
pub(super) const fn compare_exchange_order(success: u8, failure: u8) -> (Load, Store) {
    let (load, store) = order(success);

    match order(failure).0 {
        Load::Acquire => (Load::Acquire, store),
        Load::Plain => (load, store),
    }
}

/// What a read-modify-write stores, between `ldxr` and `stxr`.
#[derive(Clone, Copy)]
pub(super) enum Rmw {
    /// The operand as it is.
    Exchange,
    AddSub(AddSubOp),
    Logic(LogicOp),
}

pub(super) const fn rmw(op: AtomicOp) -> Rmw {
    match op {
        AtomicOp::Xchg => Rmw::Exchange,
        AtomicOp::Add => Rmw::AddSub(AddSubOp::Add),
        AtomicOp::Sub => Rmw::AddSub(AddSubOp::Sub),
        AtomicOp::And => Rmw::Logic(LogicOp::And),
        AtomicOp::Or => Rmw::Logic(LogicOp::Orr),
        AtomicOp::Xor => Rmw::Logic(LogicOp::Eor),
    }
}

/// How a float is truncated toward zero and saturated to an integer type, NaN becoming 0.
/// `fcvtzs` and `fcvtzu` do so for 32- and 64-bit registers.
#[derive(Clone, Copy)]
pub(super) enum ToInt {
    /// One instruction.
    Register(Size),
    /// A sequence: convert to 32 bits, then clamp to a narrow signed type.
    ClampSigned {
        lo: i32,
        hi: i32,
    },
    /// A sequence: the same for a narrow unsigned type, which has only the upper end to clamp.
    ClampUnsigned {
        hi: u32,
    },
}

const fn clamp_signed(lo: i32, hi: i32) -> ToInt {
    ToInt::ClampSigned {
        lo,
        hi,
    }
}

pub(super) const fn to_int(signed: bool, to: Ty) -> ToInt {
    match (signed, to) {
        (true, Ty::I8) => clamp_signed(i8::MIN as i32, i8::MAX as i32),
        (true, Ty::I16) => clamp_signed(i16::MIN as i32, i16::MAX as i32),
        (false, Ty::I8) => ToInt::ClampUnsigned {
            hi: u8::MAX as u32,
        },
        (false, Ty::I16) => ToInt::ClampUnsigned {
            hi: u16::MAX as u32,
        },
        (_, Ty::I32) => ToInt::Register(Size::W),
        _ => ToInt::Register(Size::X),
    }
}
