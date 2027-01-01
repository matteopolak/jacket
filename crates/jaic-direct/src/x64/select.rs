//! Which x86-64 instruction each IR operation is. Only what is not a one-to-one choice is
//! written out as code ([`super::ops`]): division, shifts by a register, and most conversions.
use jaic::ir::{
    AtomicOp, BinOp, CmpOp, LaneKind, LaneOp, LaneSpec, MathOp, ORDER_SEQ_CST, Ty, UnOp,
};
use jaic_asm::x64::{Alu, Cond, FArith, Packed, PackedImm, Shift, Size, UnaryOp};

use crate::select::Divide;
use crate::symbols::Helper;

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

/// How a float math function is done. SSE2 has no rounding instruction (`roundsd` is SSE4.1),
/// so rounding calls the C library.
#[derive(Clone, Copy)]
pub(super) enum Math {
    /// One instruction, `sqrtss` or `sqrtsd`.
    Sqrt,
    /// A sequence: the value goes through a general register, which loses its sign bit.
    ClearSign,
    /// A library call: the function for `f64`, and for `f32`.
    Call(Helper, Helper),
}

pub(super) const fn math(op: MathOp) -> Math {
    match op {
        MathOp::Sqrt => Math::Sqrt,
        MathOp::Abs => Math::ClearSign,
        MathOp::Sin => Math::Call(Helper::Sin, Helper::SinF),
        MathOp::Cos => Math::Call(Helper::Cos, Helper::CosF),
        MathOp::Floor => Math::Call(Helper::Floor, Helper::FloorF),
        MathOp::Ceil => Math::Call(Helper::Ceil, Helper::CeilF),
        MathOp::Trunc => Math::Call(Helper::Trunc, Helper::TruncF),
        MathOp::RoundAway => Math::Call(Helper::Round, Helper::RoundF),
        MathOp::RoundEven => Math::Call(Helper::Nearbyint, Helper::NearbyintF),
        MathOp::Fma => Math::Call(Helper::Fma, Helper::FmaF),
    }
}

/// How one piece of an element-wise vector operation is done: `x = x op y`, with SSE2 (or the
/// same sequence on `ymm` registers).
#[derive(Clone, Copy)]
pub(super) enum Lanes {
    /// `x` is already the broadcast scalar.
    Splat,
    /// One instruction.
    Packed(Packed),
    /// `cmpps` or `cmppd` with this predicate.
    FloatCompare(PackedImm, u8),
    /// A sequence: the compare with its operands the other way round.
    FloatCompareSwapped(PackedImm, u8),
    /// A sequence: every bit flipped.
    Not,
    /// A sequence: the instruction that compares for equality, then [`Lanes::Not`].
    NotEqual(Packed),
    /// A sequence for 64-bit lanes, which SSE2 cannot compare whole: `==` or, negated, `!=`.
    EqualQwords {
        negate: bool,
    },
    /// A sequence: `x > y`, or `y > x` when `swapped`, which `negate` turns into `<=` or `>=`.
    Greater {
        swapped: bool,
        negate: bool,
    },
    /// A sequence: `x` where it is the smaller (`min`) or the larger, else `y`.
    Pick {
        min: bool,
    },
    /// A sequence: there is no `pmull` of bytes.
    MultiplyBytes,
    /// A sequence: `pmuludq` does the even lanes, so once more for the odd ones.
    MultiplyDwords,
    /// A sequence: the low halves and the cross products.
    MultiplyQwords,
    /// A reduction or `to_bits`: no [`Inst::Vector`](jaic::ir::Inst::Vector) has one.
    NotElementwise,
}

/// The signed greater-than compare of lanes of `size` bytes; 64-bit lanes are put together from
/// the 32-bit one.
pub(super) const fn greater_than(size: u8) -> Packed {
    match size {
        1 => Packed::Pcmpgtb,
        2 => Packed::Pcmpgtw,
        _ => Packed::Pcmpgtd,
    }
}

/// The integer instruction of `add` or `sub` for lanes of `size` bytes.
const fn by_size(size: u8, ops: [Packed; 4]) -> Lanes {
    Lanes::Packed(ops[size.trailing_zeros() as usize])
}

/// The instruction of float lanes, `ps` or `pd`.
const fn float_of(size: u8, single: Packed, double: Packed) -> Lanes {
    Lanes::Packed(if size == 8 {
        double
    } else {
        single
    })
}

const fn float_compare(size: u8, predicate: u8, swapped: bool) -> Lanes {
    let op = if size == 8 {
        PackedImm::Cmppd
    } else {
        PackedImm::Cmpps
    };

    if swapped {
        Lanes::FloatCompareSwapped(op, predicate)
    } else {
        Lanes::FloatCompare(op, predicate)
    }
}

const fn float_lanes(op: LaneOp, size: u8) -> Lanes {
    match op {
        LaneOp::Splat => Lanes::Splat,
        LaneOp::Add => float_of(size, Packed::Addps, Packed::Addpd),
        LaneOp::Sub => float_of(size, Packed::Subps, Packed::Subpd),
        LaneOp::Mul => float_of(size, Packed::Mulps, Packed::Mulpd),
        LaneOp::Min => float_of(size, Packed::Minps, Packed::Minpd),
        LaneOp::Max => float_of(size, Packed::Maxps, Packed::Maxpd),
        LaneOp::Eq => float_compare(size, 0, false),
        LaneOp::Lt => float_compare(size, 1, false),
        LaneOp::Le => float_compare(size, 2, false),
        LaneOp::Ne => float_compare(size, 4, false),
        // Only `<` and `<=` are there.
        LaneOp::Gt => float_compare(size, 1, true),
        LaneOp::Ge => float_compare(size, 2, true),
        // Masks are integer lanes.
        LaneOp::And => Lanes::Packed(Packed::Pand),
        LaneOp::Or => Lanes::Packed(Packed::Por),
        LaneOp::Xor => Lanes::Packed(Packed::Pxor),
        LaneOp::Not => Lanes::Not,
        LaneOp::ToBits | LaneOp::ReduceOr | LaneOp::ReduceAnd => Lanes::NotElementwise,
    }
}

const fn int_lanes(op: LaneOp, size: u8, signed: bool) -> Lanes {
    let equal = match size {
        1 => Packed::Pcmpeqb,
        2 => Packed::Pcmpeqw,
        _ => Packed::Pcmpeqd,
    };

    match op {
        LaneOp::Splat => Lanes::Splat,
        LaneOp::Add => by_size(
            size,
            [Packed::Paddb, Packed::Paddw, Packed::Paddd, Packed::Paddq],
        ),
        LaneOp::Sub => by_size(
            size,
            [Packed::Psubb, Packed::Psubw, Packed::Psubd, Packed::Psubq],
        ),
        LaneOp::Mul => match size {
            1 => Lanes::MultiplyBytes,
            2 => Lanes::Packed(Packed::Pmullw),
            4 => Lanes::MultiplyDwords,
            _ => Lanes::MultiplyQwords,
        },
        LaneOp::And => Lanes::Packed(Packed::Pand),
        LaneOp::Or => Lanes::Packed(Packed::Por),
        LaneOp::Xor => Lanes::Packed(Packed::Pxor),
        LaneOp::Not => Lanes::Not,
        LaneOp::Eq if size == 8 => Lanes::EqualQwords {
            negate: false,
        },
        LaneOp::Eq => Lanes::Packed(equal),
        LaneOp::Ne if size == 8 => Lanes::EqualQwords {
            negate: true,
        },
        LaneOp::Ne => Lanes::NotEqual(equal),
        LaneOp::Gt => Lanes::Greater {
            swapped: false,
            negate: false,
        },
        LaneOp::Lt => Lanes::Greater {
            swapped: true,
            negate: false,
        },
        // `a >= b` is not `b > a`, and `a <= b` is not `a > b`.
        LaneOp::Ge => Lanes::Greater {
            swapped: true,
            negate: true,
        },
        LaneOp::Le => Lanes::Greater {
            swapped: false,
            negate: true,
        },
        // SSE2 has these for unsigned bytes and signed words only.
        LaneOp::Min => match (size, signed) {
            (1, false) => Lanes::Packed(Packed::Pminub),
            (2, true) => Lanes::Packed(Packed::Pminsw),
            _ => Lanes::Pick {
                min: true,
            },
        },
        LaneOp::Max => match (size, signed) {
            (1, false) => Lanes::Packed(Packed::Pmaxub),
            (2, true) => Lanes::Packed(Packed::Pmaxsw),
            _ => Lanes::Pick {
                min: false,
            },
        },
        LaneOp::ToBits | LaneOp::ReduceOr | LaneOp::ReduceAnd => Lanes::NotElementwise,
    }
}

pub(super) const fn lanes(spec: LaneSpec) -> Lanes {
    match spec.kind {
        LaneKind::Float => float_lanes(spec.op, spec.size),
        LaneKind::Signed => int_lanes(spec.op, spec.size, true),
        LaneKind::Unsigned => int_lanes(spec.op, spec.size, false),
    }
}

/// How an atomic store is done. x86-64 keeps every load and store of memory in program order but
/// a store before a later load, which only a sequentially consistent store must prevent; so every
/// load, and every other store, is a `mov`.
#[derive(Clone, Copy)]
pub(super) enum AtomicStore {
    Mov,
    /// `xchg`, which locks.
    Exchange,
}

pub(super) const fn atomic_store(order: u8) -> AtomicStore {
    match order {
        ORDER_SEQ_CST => AtomicStore::Exchange,
        _ => AtomicStore::Mov,
    }
}

/// How a read-modify-write is done. A locked instruction is sequentially consistent, whatever
/// order was asked for; so is `lock cmpxchg`, the compare-exchange.
#[derive(Clone, Copy)]
pub(super) enum Rmw {
    /// `xchg`.
    Exchange,
    /// `lock xadd`.
    Add,
    /// A sequence: `neg`, then `lock xadd`.
    Subtract,
    /// A loop: `lock xadd` is the only one that gives the old value back, so the new one is
    /// computed and stored with `lock cmpxchg` until memory has not changed in between.
    Loop(Alu),
}

pub(super) const fn rmw(op: AtomicOp) -> Rmw {
    match op {
        AtomicOp::Xchg => Rmw::Exchange,
        AtomicOp::Add => Rmw::Add,
        AtomicOp::Sub => Rmw::Subtract,
        AtomicOp::And => Rmw::Loop(Alu::And),
        AtomicOp::Or => Rmw::Loop(Alu::Or),
        AtomicOp::Xor => Rmw::Loop(Alu::Xor),
    }
}

/// How an integer becomes a float. `cvtsi2ss` and `cvtsi2sd` read a signed 64-bit register.
#[derive(Clone, Copy)]
pub(super) enum FromInt {
    /// The instruction on the register as it is.
    Signed64,
    /// A sequence: `movsx` to 64 bits first.
    SignExtend(Size),
    /// A sequence: zero-extended to 64 bits first, which makes it a positive signed number.
    ZeroExtend(Size),
    /// A sequence: with the top bit set, halve (keeping the lost bit as a sticky bit), convert
    /// and double.
    Unsigned64,
}

pub(super) const fn from_int(signed: bool, size: Size) -> FromInt {
    match (signed, size) {
        (true, Size::B8) => FromInt::Signed64,
        (true, _) => FromInt::SignExtend(size),
        (false, Size::B8) => FromInt::Unsigned64,
        (false, _) => FromInt::ZeroExtend(size),
    }
}

/// How a float is truncated toward zero and saturated to an integer type, NaN becoming 0.
/// `cvttsd2si` converts to a signed register and answers `i64::MIN` for NaN and out of range.
#[derive(Clone, Copy)]
pub(super) enum ToInt {
    /// A sequence: convert, and sort out an answer of `i64::MIN`.
    Signed64,
    /// The same, then clamp to the type's range.
    Clamped {
        lo: i64,
        hi: i64,
    },
    /// A sequence: from 2^63 up, convert `x - 2^63` and set the top bit.
    Unsigned64,
}

const fn clamped(lo: i64, hi: i64) -> ToInt {
    ToInt::Clamped {
        lo,
        hi,
    }
}

pub(super) const fn to_int(signed: bool, to: Ty) -> ToInt {
    match (signed, to) {
        (true, Ty::I8) => clamped(i8::MIN as i64, i8::MAX as i64),
        (true, Ty::I16) => clamped(i16::MIN as i64, i16::MAX as i64),
        (true, Ty::I32) => clamped(i32::MIN as i64, i32::MAX as i64),
        (true, _) => ToInt::Signed64,
        (false, Ty::I8) => clamped(0, u8::MAX as i64),
        (false, Ty::I16) => clamped(0, u16::MAX as i64),
        (false, Ty::I32) => clamped(0, u32::MAX as i64),
        (false, _) => ToInt::Unsigned64,
    }
}
