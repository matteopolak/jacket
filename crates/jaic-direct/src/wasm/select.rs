//! Which wasm instruction each IR operation is. Only what is not a one-to-one choice is written
//! out as code ([`super::lower`]): division's check, shifts by a variable, narrow types,
//! saturation, and the sequences for what wasm lacks.
use jaic::ir::{AtomicOp, BinOp, CmpOp, LaneKind, LaneOp, LaneSpec, MathOp, Ty};
use jaic_object::WasmTy;

use super::emit::{Mem, Op};
use super::simd::Simd;

/// The ops of one integer width.
pub(super) struct IntOps {
    pub(super) ty: WasmTy,
    pub(super) add: Op,
    pub(super) sub: Op,
    pub(super) mul: Op,
    pub(super) and: Op,
    pub(super) or: Op,
    pub(super) xor: Op,
    pub(super) shl: Op,
    pub(super) shr_s: Op,
    pub(super) shr_u: Op,
    pub(super) div_s: Op,
    pub(super) div_u: Op,
    pub(super) rem_s: Op,
    pub(super) rem_u: Op,
    pub(super) eq: Op,
    pub(super) ne: Op,
    pub(super) lt_u: Op,
    pub(super) lt_s: Op,
    pub(super) gt_u: Op,
    pub(super) gt_s: Op,
    pub(super) le_u: Op,
    pub(super) le_s: Op,
    pub(super) ge_u: Op,
    pub(super) ge_s: Op,
    pub(super) clz: Op,
    pub(super) ctz: Op,
    pub(super) popcnt: Op,
    pub(super) rotl: Op,
    pub(super) rotr: Op,
    pub(super) bits: u32,
}

const I32_OPS: IntOps = IntOps {
    ty: WasmTy::I32,
    add: Op::I32Add,
    sub: Op::I32Sub,
    mul: Op::I32Mul,
    and: Op::I32And,
    or: Op::I32Or,
    xor: Op::I32Xor,
    shl: Op::I32Shl,
    shr_s: Op::I32ShrS,
    shr_u: Op::I32ShrU,
    div_s: Op::I32DivS,
    div_u: Op::I32DivU,
    rem_s: Op::I32RemS,
    rem_u: Op::I32RemU,
    eq: Op::I32Eq,
    ne: Op::I32Ne,
    lt_u: Op::I32LtU,
    lt_s: Op::I32LtS,
    gt_u: Op::I32GtU,
    gt_s: Op::I32GtS,
    le_u: Op::I32LeU,
    le_s: Op::I32LeS,
    ge_u: Op::I32GeU,
    ge_s: Op::I32GeS,
    clz: Op::I32Clz,
    ctz: Op::I32Ctz,
    popcnt: Op::I32Popcnt,
    rotl: Op::I32Rotl,
    rotr: Op::I32Rotr,
    bits: 32,
};

const I64_OPS: IntOps = IntOps {
    ty: WasmTy::I64,
    add: Op::I64Add,
    sub: Op::I64Sub,
    mul: Op::I64Mul,
    and: Op::I64And,
    or: Op::I64Or,
    xor: Op::I64Xor,
    shl: Op::I64Shl,
    shr_s: Op::I64ShrS,
    shr_u: Op::I64ShrU,
    div_s: Op::I64DivS,
    div_u: Op::I64DivU,
    rem_s: Op::I64RemS,
    rem_u: Op::I64RemU,
    eq: Op::I64Eq,
    ne: Op::I64Ne,
    lt_u: Op::I64LtU,
    lt_s: Op::I64LtS,
    gt_u: Op::I64GtU,
    gt_s: Op::I64GtS,
    le_u: Op::I64LeU,
    le_s: Op::I64LeS,
    ge_u: Op::I64GeU,
    ge_s: Op::I64GeS,
    clz: Op::I64Clz,
    ctz: Op::I64Ctz,
    popcnt: Op::I64Popcnt,
    rotl: Op::I64Rotl,
    rotr: Op::I64Rotr,
    bits: 64,
};

pub(super) const fn int_ops(w: WasmTy) -> &'static IntOps {
    if matches!(w, WasmTy::I64) {
        &I64_OPS
    } else {
        &I32_OPS
    }
}

/// The instruction of an addition, subtraction, multiplication, bitwise operation or float
/// division on operands of `w`.
pub(super) const fn bin(op: BinOp, w: WasmTy) -> Op {
    let f32 = matches!(w, WasmTy::F32);
    let ints = int_ops(w);

    match op {
        BinOp::Add => ints.add,
        BinOp::Sub => ints.sub,
        BinOp::Mul => ints.mul,
        BinOp::And => ints.and,
        BinOp::Or => ints.or,
        BinOp::Xor => ints.xor,
        BinOp::FAdd if f32 => Op::F32Add,
        BinOp::FAdd => Op::F64Add,
        BinOp::FSub if f32 => Op::F32Sub,
        BinOp::FSub => Op::F64Sub,
        BinOp::FMul if f32 => Op::F32Mul,
        BinOp::FMul => Op::F64Mul,
        BinOp::FDiv if f32 => Op::F32Div,
        BinOp::FDiv => Op::F64Div,
        _ => panic!("not one instruction"),
    }
}

/// The comparison `op` of operands of `w`; an integer one of extended operands.
pub(super) const fn cmp(op: CmpOp, w: WasmTy) -> Op {
    let f32 = matches!(w, WasmTy::F32);
    let ints = int_ops(w);

    match op {
        CmpOp::Eq => ints.eq,
        CmpOp::Ne => ints.ne,
        CmpOp::SLt => ints.lt_s,
        CmpOp::SLe => ints.le_s,
        CmpOp::SGt => ints.gt_s,
        CmpOp::SGe => ints.ge_s,
        CmpOp::ULt => ints.lt_u,
        CmpOp::ULe => ints.le_u,
        CmpOp::UGt => ints.gt_u,
        CmpOp::UGe => ints.ge_u,
        CmpOp::FEq if f32 => Op::F32Eq,
        CmpOp::FEq => Op::F64Eq,
        CmpOp::FNe if f32 => Op::F32Ne,
        CmpOp::FNe => Op::F64Ne,
        CmpOp::FLt if f32 => Op::F32Lt,
        CmpOp::FLt => Op::F64Lt,
        CmpOp::FLe if f32 => Op::F32Le,
        CmpOp::FLe => Op::F64Le,
        CmpOp::FGt if f32 => Op::F32Gt,
        CmpOp::FGt => Op::F64Gt,
        CmpOp::FGe if f32 => Op::F32Ge,
        CmpOp::FGe => Op::F64Ge,
    }
}

/// The conversion of an integer of `from` to a float of `to`, signed or not.
pub(super) const fn int_to_float(from: WasmTy, to: WasmTy, signed: bool) -> Op {
    let wide = matches!(from, WasmTy::I64);
    let [i32s, i32u, i64s, i64u] = if matches!(to, WasmTy::F32) {
        [
            Op::F32ConvertI32S,
            Op::F32ConvertI32U,
            Op::F32ConvertI64S,
            Op::F32ConvertI64U,
        ]
    } else {
        [
            Op::F64ConvertI32S,
            Op::F64ConvertI32U,
            Op::F64ConvertI64S,
            Op::F64ConvertI64U,
        ]
    };

    match (wide, signed) {
        (false, true) => i32s,
        (false, false) => i32u,
        (true, true) => i64s,
        (true, false) => i64u,
    }
}

/// The saturating conversion of a float of `from` to an integer of `to`, signed or not.
pub(super) const fn float_to_int(from: WasmTy, to: WasmTy, signed: bool) -> Op {
    let single = matches!(from, WasmTy::F32);
    let [f32s, f32u, f64s, f64u] = if matches!(to, WasmTy::I32) {
        [
            Op::I32TruncSatF32S,
            Op::I32TruncSatF32U,
            Op::I32TruncSatF64S,
            Op::I32TruncSatF64U,
        ]
    } else {
        [
            Op::I64TruncSatF32S,
            Op::I64TruncSatF32U,
            Op::I64TruncSatF64S,
            Op::I64TruncSatF64U,
        ]
    };

    match (single, signed) {
        (true, true) => f32s,
        (true, false) => f32u,
        (false, true) => f64s,
        (false, false) => f64u,
    }
}

/// Whether `op` compares lanes, giving a mask.
pub(super) const fn compares(op: LaneOp) -> bool {
    matches!(
        op,
        LaneOp::Eq | LaneOp::Ne | LaneOp::Lt | LaneOp::Le | LaneOp::Gt | LaneOp::Ge
    )
}

/// The operation on two values that is `op` on one lane of `kind`.
pub(super) const fn lane_bin(op: LaneOp, kind: LaneKind) -> BinOp {
    let float = matches!(kind, LaneKind::Float);

    match op {
        LaneOp::Add if float => BinOp::FAdd,
        LaneOp::Add => BinOp::Add,
        LaneOp::Sub if float => BinOp::FSub,
        LaneOp::Sub => BinOp::Sub,
        LaneOp::Mul if float => BinOp::FMul,
        LaneOp::Mul => BinOp::Mul,
        LaneOp::And => BinOp::And,
        LaneOp::Or => BinOp::Or,
        LaneOp::Xor => BinOp::Xor,
        _ => panic!("not an element-wise operation"),
    }
}

/// The comparison of two values that is `op` on lanes of `kind`.
pub(super) const fn lane_cmp(op: LaneOp, kind: LaneKind) -> CmpOp {
    use CmpOp as C;

    let [float, signed, unsigned] = match op {
        LaneOp::Eq => [C::FEq, C::Eq, C::Eq],
        LaneOp::Ne => [C::FNe, C::Ne, C::Ne],
        LaneOp::Lt => [C::FLt, C::SLt, C::ULt],
        LaneOp::Le => [C::FLe, C::SLe, C::ULe],
        LaneOp::Gt => [C::FGt, C::SGt, C::UGt],
        LaneOp::Ge => [C::FGe, C::SGe, C::UGe],
        _ => panic!("not a comparison"),
    };

    match kind {
        LaneKind::Float => float,
        LaneKind::Unsigned => unsigned,
        LaneKind::Signed => signed,
    }
}

/// The load of one lane, an integer narrower than 32 bits extended as its kind says.
pub(super) const fn lane_load(kind: LaneKind, size: u8) -> Mem {
    let signed = matches!(kind, LaneKind::Signed);

    match (kind, size) {
        (LaneKind::Float, 4) => Mem::F32Load,
        (LaneKind::Float, _) => Mem::F64Load,
        (_, 1) if signed => Mem::I32Load8S,
        (_, 1) => Mem::I32Load8U,
        (_, 2) if signed => Mem::I32Load16S,
        (_, 2) => Mem::I32Load16U,
        (_, 4) => Mem::I32Load,
        _ => Mem::I64Load,
    }
}

/// The store of one lane of `spec`'s result.
pub(super) const fn lane_store(spec: LaneSpec) -> Mem {
    // A comparison of floats gives an integer mask.
    let float = matches!(spec.kind, LaneKind::Float) && !compares(spec.op);

    match spec.size {
        1 => Mem::I32Store8,
        2 => Mem::I32Store16,
        4 if float => Mem::F32Store,
        4 => Mem::I32Store,
        _ if float => Mem::F64Store,
        _ => Mem::I64Store,
    }
}

/// The instruction of `spec`'s lane size among those of 8, 16, 32 and 64 bits.
pub(super) fn sized(spec: LaneSpec, ops: [Simd; 4]) -> Simd {
    ops[spec.size.trailing_zeros() as usize]
}

/// `op` on lanes of `spec`'s size for signed or unsigned integers.
fn signed(spec: LaneSpec, signed: [Simd; 4], unsigned: [Simd; 4]) -> Simd {
    sized(
        spec,
        if spec.kind == LaneKind::Signed {
            signed
        } else {
            unsigned
        },
    )
}

/// The instruction of `spec`'s float lanes, of 32 or 64 bits.
pub(super) fn float(spec: LaneSpec, single: Simd, double: Simd) -> Simd {
    if spec.size == 8 {
        double
    } else {
        single
    }
}

/// The `simd128` instruction of an element-wise operation of two vectors that has one. The byte
/// multiply, the 64-bit `min` and `max` and the float ones are sequences beside the lowering.
pub(super) fn simd(spec: LaneSpec) -> Simd {
    use LaneOp as L;
    use Simd as S;

    let floating = spec.kind == LaneKind::Float;

    match spec.op {
        L::Add if floating => float(spec, S::AddF32, S::AddF64),
        L::Add => sized(spec, [S::AddI8, S::AddI16, S::AddI32, S::AddI64]),
        L::Sub if floating => float(spec, S::SubF32, S::SubF64),
        L::Sub => sized(spec, [S::SubI8, S::SubI16, S::SubI32, S::SubI64]),
        L::Mul if floating => float(spec, S::MulF32, S::MulF64),
        // The byte multiply is a sequence, beside the lowering.
        L::Mul => sized(spec, [S::MulI16, S::MulI16, S::MulI32, S::MulI64]),
        L::And => S::And,
        L::Or => S::Or,
        L::Xor => S::Xor,
        L::Min => signed(
            spec,
            [S::MinSI8, S::MinSI16, S::MinSI32, S::MinSI32],
            [S::MinUI8, S::MinUI16, S::MinUI32, S::MinUI32],
        ),
        L::Max => signed(
            spec,
            [S::MaxSI8, S::MaxSI16, S::MaxSI32, S::MaxSI32],
            [S::MaxUI8, S::MaxUI16, S::MaxUI32, S::MaxUI32],
        ),
        L::Eq if floating => float(spec, S::EqF32, S::EqF64),
        L::Eq => sized(spec, [S::EqI8, S::EqI16, S::EqI32, S::EqI64]),
        L::Ne if floating => float(spec, S::NeF32, S::NeF64),
        L::Ne => sized(spec, [S::NeI8, S::NeI16, S::NeI32, S::NeI64]),
        L::Lt if floating => float(spec, S::LtF32, S::LtF64),
        L::Lt => signed(
            spec,
            [S::LtSI8, S::LtSI16, S::LtSI32, S::LtSI64],
            [S::LtUI8, S::LtUI16, S::LtUI32, S::LtSI64],
        ),
        L::Gt if floating => float(spec, S::GtF32, S::GtF64),
        L::Gt => signed(
            spec,
            [S::GtSI8, S::GtSI16, S::GtSI32, S::GtSI64],
            [S::GtUI8, S::GtUI16, S::GtUI32, S::GtSI64],
        ),
        L::Le if floating => float(spec, S::LeF32, S::LeF64),
        L::Le => signed(
            spec,
            [S::LeSI8, S::LeSI16, S::LeSI32, S::LeSI64],
            [S::LeUI8, S::LeUI16, S::LeUI32, S::LeSI64],
        ),
        L::Ge if floating => float(spec, S::GeF32, S::GeF64),
        L::Ge => signed(
            spec,
            [S::GeSI8, S::GeSI16, S::GeSI32, S::GeSI64],
            [S::GeUI8, S::GeUI16, S::GeUI32, S::GeSI64],
        ),
        L::Splat | L::Not | L::ToBits | L::ReduceOr | L::ReduceAnd => {
            unreachable!("not an operation of two vectors")
        }
    }
}

/// The `math.h` functions a module imports for itself, in the order of
/// [`libm`](super::lower::Extra::libm).
#[derive(Clone, Copy)]
pub(super) enum Libm {
    Sin,
    Cos,
    Fma,
}

/// How a float math function is done.
#[derive(Clone, Copy)]
pub(super) enum Math {
    /// One instruction: of `f32`, and of `f64`.
    Instruction(Op, Op),
    /// A sequence: `nearest` rounds halfway cases to even.
    RoundAway,
    /// A library call.
    Call(Libm),
}

pub(super) const fn math(op: MathOp) -> Math {
    match op {
        MathOp::Sqrt => Math::Instruction(Op::F32Sqrt, Op::F64Sqrt),
        MathOp::Abs => Math::Instruction(Op::F32Abs, Op::F64Abs),
        MathOp::Floor => Math::Instruction(Op::F32Floor, Op::F64Floor),
        MathOp::Ceil => Math::Instruction(Op::F32Ceil, Op::F64Ceil),
        MathOp::Trunc => Math::Instruction(Op::F32Trunc, Op::F64Trunc),
        MathOp::RoundEven => Math::Instruction(Op::F32Nearest, Op::F64Nearest),
        MathOp::RoundAway => Math::RoundAway,
        MathOp::Sin => Math::Call(Libm::Sin),
        MathOp::Cos => Math::Call(Libm::Cos),
        MathOp::Fma => Math::Call(Libm::Fma),
    }
}

/// What an atomic read-modify-write stores: the old value combined with the operand by this, or
/// the operand alone for an exchange.
pub(super) const fn rmw(op: AtomicOp) -> Option<BinOp> {
    match op {
        AtomicOp::Xchg => None,
        AtomicOp::Add => Some(BinOp::Add),
        AtomicOp::Sub => Some(BinOp::Sub),
        AtomicOp::And => Some(BinOp::And),
        AtomicOp::Or => Some(BinOp::Or),
        AtomicOp::Xor => Some(BinOp::Xor),
    }
}

/// The load of a value of `ty`.
pub(super) const fn load(ty: Ty, wasm64: bool) -> Mem {
    match ty {
        Ty::I8 => Mem::I32Load8U,
        Ty::I16 => Mem::I32Load16U,
        Ty::I32 => Mem::I32Load,
        Ty::I64 => Mem::I64Load,
        Ty::F32 => Mem::F32Load,
        Ty::F64 => Mem::F64Load,
        Ty::Ptr if wasm64 => Mem::I64Load,
        _ => Mem::I32Load,
    }
}

/// The store of a value of `ty`.
pub(super) const fn store(ty: Ty, wasm64: bool) -> Mem {
    match ty {
        Ty::I8 => Mem::I32Store8,
        Ty::I16 => Mem::I32Store16,
        Ty::I32 => Mem::I32Store,
        Ty::I64 => Mem::I64Store,
        Ty::F32 => Mem::F32Store,
        Ty::F64 => Mem::F64Store,
        Ty::Ptr if wasm64 => Mem::I64Store,
        _ => Mem::I32Store,
    }
}
