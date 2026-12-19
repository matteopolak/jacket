//! Low-level IR shared by the interpreter and the LLVM backend.
//!
//! Values are scalars in virtual registers (`Val`), each defined exactly once.
//! Every aggregate lives in memory: locals are stack `Slot`s, and aggregate
//! parameters/results travel as pointers. Mutable locals are also slots, so no
//! phi nodes are needed (LLVM's mem2reg recovers SSA form).
//!
//! Jai calling convention (`Conv::Jai`): an optional leading context pointer,
//! then each parameter (aggregates by pointer to a caller-owned copy), then one
//! out-pointer per aggregate result. Scalar results are returned directly.
use crate::layout::DataLayout;
mod analysis;
mod builder;
mod checks;
mod checks_off;
mod escapes;
mod func;
pub mod green;
mod insts;
mod lanes;
mod legalize;
mod llvm_intrinsic;
mod null_checks;
mod program;
mod refs;
mod sink;
mod string_compare;

pub use self::analysis::{inst_vals, inst_vals_mut, term_uses, term_uses_mut};
pub(crate) use self::builder::fit;
pub use self::builder::{Builder, Mark, Vals};
pub use self::checks::{
    CAST_OF_SHIFT, CheckReason, NULL_COPY, NULL_FILL, NULL_READ, NULL_WRITE, cast_check_code,
    cast_check_target, check_message,
};
pub use self::checks_off::{CheckKind, Checks, turn_off as turn_off_checks};
pub use self::escapes::{Escape, Escaping, escaping_temporary};
pub use self::func::{
    Block, DebugField, DebugGlobal, DebugScope, DebugType, DebugTypeKind, DebugVar, Func,
    FuncDebug, FuncOrigin, InlineHint, Linkage, Slot, TraceInfo,
};
pub use self::insts::{
    AggLayout, ArmSha, AtomicOp, CAbi, CallInst, Callee, Extend, FloatBits, Inst, Intrinsic,
    IntrinsicInst, ORDER_ACQ_REL, ORDER_ACQUIRE, ORDER_RELAXED, ORDER_RELEASE, ORDER_SEQ_CST, Sig,
    Term, WideIntOp, WideOp, X86Fence, X86Prefetch, X86Sha,
};
pub use self::lanes::{LaneKind, LaneOp, LaneSpec};
pub use self::legalize::{
    Capabilities, Gap, first_gap, inst_gap, legalize_func, soft_routine, soft_routines_wanted,
    wide_int_gap,
};
pub use self::llvm_intrinsic::LlvmIntrinsic;
pub use self::null_checks::NullChecks;
pub use self::program::{
    Foreign, Global, Library, Program, Reloc, RelocTarget, Storage, TraceInfoLayout, TraceLayout,
    TraceNodeLayout,
};
pub use self::refs::{Ref, RefKind};
pub use self::sink::{Plan as SinkPlan, plan as plan_sink, sink_initializers};
pub use self::string_compare::{StringCompare, string_compare};
pub use crate::int128::Arith as WideIntArith;
pub use crate::wide_float::{Arith as WideArith, WideFloat};

/// Index into `Program::funcs`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, jaic_codec::Codec)]
pub struct FuncId(pub u32);

/// Index into `Program::globals`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, jaic_codec::Codec)]
pub struct GlobalId(pub u32);

/// Index into `Program::foreigns`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, jaic_codec::Codec)]
pub struct ForeignId(pub u32);

/// Index into `Func::vals`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, jaic_codec::Codec)]
pub struct Val(pub u32);

/// Index into `Func::blocks`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, jaic_codec::Codec)]
pub struct BlockId(pub u32);

/// Index into `Func::slots`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, jaic_codec::Codec)]
pub struct SlotId(pub u32);

/// Scalar register classes. Booleans are `I8` holding 0 or 1.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, jaic_codec::Codec)]
pub enum Ty {
    I8,
    I16,
    I32,
    I64,
    F32,
    F64,
    Ptr,
    /// A C `long double` wider than `f64` (x87 extended, or binary128): 16 bytes of memory.
    /// Only aggregate layouts (`AggLayout::fields`) use these two; no `Val` has them, since
    /// such values live in memory and the `Wide` intrinsic works on their addresses.
    F80,
    F128,
}

impl Ty {
    /// Bytes in memory on a target laid out as `layout`: a pointer is the target's, and an x87
    /// `long double` is 12 bytes on i686 and 16 on x86-64.
    pub fn size(self, layout: &DataLayout) -> u64 {
        match self {
            Ty::I8 => 1,
            Ty::I16 => 2,
            Ty::I32 | Ty::F32 => 4,
            Ty::I64 | Ty::F64 => 8,
            Ty::Ptr => layout.ptr_bytes(),
            Ty::F80 => layout.f80_size as u64,
            Ty::F128 => 16,
        }
    }

    /// Bytes of a class whose size is the same on every target: the integers and `float32` and
    /// `float64` (the lanes of vector code and the widths of arithmetic). A pointer or an x87
    /// `long double` has no such size, so asking one is a bug: use [`Ty::size`].
    pub fn numeric_size(self) -> u64 {
        match self {
            Ty::I8 => 1,
            Ty::I16 => 2,
            Ty::I32 | Ty::F32 => 4,
            Ty::I64 | Ty::F64 => 8,
            Ty::F128 => 16,
            Ty::Ptr | Ty::F80 => {
                unreachable!("the size of {self:?} depends on the target's data layout")
            }
        }
    }

    /// The alignment in bytes on a target laid out as `layout`.
    pub fn align(self, layout: &DataLayout) -> u64 {
        match self {
            Ty::I8 => layout.int_align_of(1),
            Ty::I16 => layout.int_align_of(2),
            Ty::I32 => layout.int_align_of(4),
            Ty::I64 => layout.int_align_of(8),
            Ty::F32 => layout.float_align_of(4),
            Ty::F64 => layout.float_align_of(8),
            Ty::Ptr => layout.pointer_align as u64,
            Ty::F80 => layout.f80_align as u64,
            Ty::F128 => 16,
        }
    }

    /// The memory-only class of a `long double` format; `float16` has none.
    pub fn wide(fmt: WideFloat) -> Option<Ty> {
        match fmt {
            WideFloat::X87 => Some(Ty::F80),
            WideFloat::Binary128 | WideFloat::LongBinary128 => Some(Ty::F128),
            WideFloat::Binary16 => None,
        }
    }

    pub fn is_float(self) -> bool {
        matches!(self, Ty::F32 | Ty::F64)
    }

    pub fn int(bytes: u64) -> Ty {
        match bytes {
            1 => Ty::I8,
            2 => Ty::I16,
            4 => Ty::I32,
            _ => Ty::I64,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, jaic_codec::Codec)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    SDiv,
    UDiv,
    SRem,
    URem,
    And,
    Or,
    Xor,
    Shl,
    LShr,
    AShr,
    Rotl,
    Rotr,
    FAdd,
    FSub,
    FMul,
    FDiv,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, jaic_codec::Codec)]
pub enum CmpOp {
    Eq,
    Ne,
    SLt,
    SLe,
    SGt,
    SGe,
    ULt,
    ULe,
    UGt,
    UGe,
    FEq,
    FNe,
    FLt,
    FLe,
    FGt,
    FGe,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, jaic_codec::Codec)]
pub enum ConvOp {
    Trunc,
    ZExt,
    SExt,
    FToS,
    FToU,
    SToF,
    UToF,
    FExt,
    FTrunc,
    /// Same-size reinterpretation (int <-> float, ptr <-> int).
    Bitcast,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, jaic_codec::Codec)]
pub enum UnOp {
    Neg,
    Not,
    FNeg,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, jaic_codec::Codec)]
pub enum Conv {
    Jai,
    C,
}
