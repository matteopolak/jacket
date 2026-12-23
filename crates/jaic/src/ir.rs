//! Low-level IR shared by the interpreter and the LLVM backend.
//!
//! Values are scalars in virtual registers (`Val`), each defined exactly once.
//! Every aggregate lives in memory: locals are stack `Slot`s, and aggregate
//! parameters/results travel as pointers. Mutable locals are also slots, so no
//! phi nodes are needed (LLVM's mem2reg recovers SSA form).
//!
//! Jai calling convention (`Conv::Jai`): an optional leading context pointer,
//! then each parameter (aggregates by pointer to a caller-owned copy), then one
//! out-pointer per aggregate result. Scalar results are returned directly, at most
//! two integers or pointers and two floats (one float on Microsoft x64): later
//! ones get out-pointers too, so that every backend places results alike.
//!
//! `crates/jaic/src/ir.rs` defines the one IR that `sema/lower.rs` produces and both the interpreter (`interp/`) and the LLVM backend (`crates/jaic-llvm`) consume. A whole compilation is one `ir::Program`.
//!
//! ## Structure of the IR
//!
//! - Scalars live in virtual registers, each defined once (`I8 I16 I32 I64 F32 F64 Ptr`; bools are `I8`). Aggregates always live in memory. Locals are stack `Slot`s, so there are no phi nodes; LLVM's mem2reg recovers SSA.
//! - A `Func` is `Block`s of `Inst`s, each ending in one `Term` (`Jump`, `Branch`, `Switch`, `Ret`, `Unreachable`).
//! - `Conv::Jai` passes an optional context pointer, then parameters (aggregates by pointer to the caller's value), then one out-pointer per aggregate result and per scalar result past the registers every backend shares (`Compiler::result_in_memory`). `Conv::C` is the platform ABI (C ABI).
//! - The callee reads an aggregate parameter in place. `Builder::param_copy` emits an entry copy anyway and `finish` drops it unless the body took `*p` of the whole parameter (`note_address_taken`), so a pointer to a member (`p.bytes.data`) points into the caller's variable. `#compile_time` procedures, which may assign to parameters, always copy.
//! - `Program` holds lazily lowered functions, globals (bytes plus relocations), foreigns, the globals reset before `main`, the stack-trace layout and debug info tables.
//! - A constant that needs an address while lowering (an argument passed by pointer, a cast to `Any`) is copied to a stack slot by `Compiler::spill_temporary`. When a body is lowered, `ir::escaping_temporary` follows those copies' addresses through offsets, integer casts and arithmetic, and through stack memory. If one is returned, written to result memory or stored in a global, the compile fails with an internal compiler error at the constant. Such a pointer has to point at the constant's lasting storage (`Compiler::storage_address`) instead.
//! - `Func::trusted` lists values never null (context pointer, stack-trace addresses, incoming aggregate parameters) so native code skips null checks and marks such parameters `nonnull`. `Inst::PtrAdd { inbounds }` is set only by the builder's allocation proof (LLVM backend). `Func::inline` becomes `alwaysinline` / `noinline`.
//!
//! ## Changing the IR
//!
//! - New instruction or intrinsic: add the variant in `ir.rs`, emit it from sema, implement it in `interp/` and `crates/jaic-llvm/src/lower.rs`. A backend missing a variant fails to compile.
//! - Keep `Inst` small (24 bytes, asserted); function bodies are a large share of compiler memory. Box big operands.
//! - Keep aggregates in memory; aggregate-valued registers would break both backends and the C ABI.
//! - `jaic file.jai -emit_ir out.ll` writes the LLVM IR, the quickest way to inspect lowering.
//!
//! ## Temporaries a branch reads
//!
//! A macro fills the slots of its parameters (a default message, the caller's location, the argument list of `assert(ok, "bad %", x)`) before its body runs, and only the failing side of `if !ok` looks at them. `ir::sink_initializers` moves the stores, copies and fills of such a slot to the start of that side, and drops the ones nothing reads, in the procedures that call a `@Cold` one (`assert_helper`). `prepare_compiled_output` runs it before a native backend sees the program, and the interpreter plans the same moves when it builds ops (`ir::plan_sink`).
//!
//! A slot moves only when every use of its address is a write, a read in the successor, a copy into another moving slot, or the address stored into another moving slot (an argument list pointing at its elements), and each value stored into it has one definition. Slots a debugger shows as variables never move. `-dev_no_sink` turns the pass off.
use crate::layout::DataLayout;
mod analysis;
mod builder;
mod checks;
mod checks_off;
mod escapes;
mod feature_copies;
mod func;
pub mod green;
mod inline;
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
pub use self::feature_copies::add_feature_copies;
pub use self::func::{
    Block, DebugField, DebugGlobal, DebugScope, DebugType, DebugTypeKind, DebugVar, Func,
    FuncDebug, FuncOrigin, InlineHint, Linkage, Slot, TraceInfo,
};
pub(crate) use self::inline::inline_calls;
pub use self::insts::{
    AggLayout, ArmSha, AtomicOp, CAbi, CallInst, Callee, Extend, FloatBits, Inst, Intrinsic,
    IntrinsicInst, ORDER_ACQ_REL, ORDER_ACQUIRE, ORDER_RELAXED, ORDER_RELEASE, ORDER_SEQ_CST, Sig,
    Term, WideIntOp, WideOp, X86Fence, X86Inst, X86Prefetch, X86Sha,
};
pub(crate) use self::lanes::use_vector_op;
pub use self::lanes::{LaneKind, LaneOp, LaneProc, LaneSpec, VectorOps};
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
