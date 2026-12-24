//! Instructions, terminators, intrinsics and callee signatures.
use super::{
    BinOp, BlockId, CmpOp, Conv, ConvOp, ForeignId, FuncId, GlobalId, SlotId, Ty, UnOp, Val,
};
use crate::wide_float::{Arith as WideArith, WideFloat};

/// A float constant, hashed and compared by its bits so a function can be fingerprinted; it
/// prints as the float does.
#[derive(Clone, Copy, PartialEq, jaic_codec::Codec)]
pub struct FloatBits(pub f64);

impl std::fmt::Debug for FloatBits {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&self.0, f)
    }
}

impl std::hash::Hash for FloatBits {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.to_bits().hash(state);
    }
}

/// Memory orders of the atomic intrinsics (the `Memory_Order` enum of `stdlib/Atomics.jai`).
pub const ORDER_RELAXED: u8 = 0;

pub const ORDER_ACQUIRE: u8 = 1;
pub const ORDER_RELEASE: u8 = 2;
pub const ORDER_ACQ_REL: u8 = 3;
pub const ORDER_SEQ_CST: u8 = 4;

/// The operation of an `Intrinsic::AtomicRmw`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, jaic_codec::Codec)]
pub enum AtomicOp {
    Xchg,
    Add,
    Sub,
    And,
    Or,
    Xor,
}

/// The fence of an [`Intrinsic::X86Fence`]: `Load` is `lfence`, `Store` is `sfence` and `Full` is `mfence`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, jaic_codec::Codec)]
pub enum X86Fence {
    Load,
    Store,
    Full,
}

/// The hint of an [`Intrinsic::X86Prefetch`]: `T0`, `T1` and `T2` are `prefetcht0` to `prefetcht2`, and `NonTemporal` is `prefetchnta`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, jaic_codec::Codec)]
pub enum X86Prefetch {
    T0,
    T1,
    T2,
    NonTemporal,
}

/// An x86-64 instruction that an `#asm` block names, the operation of an [`Intrinsic::X86Inst`].
/// Native x86-64 code runs the instruction itself; the interpreter computes it. Sema emits it only
/// for an x86-64 target, so no other backend sees it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, jaic_codec::Codec)]
pub enum X86Inst {
    /// `(x)`: 16, 32 or 64 bits, as `lzcnt` and `tzcnt`.
    Popcnt,
    Lzcnt,
    Tzcnt,
    /// `(x)`: 32 or 64 bits, as the rest of BMI1 and BMI2.
    Blsr,
    Blsi,
    Blsmsk,
    /// `(a, b) -> !a & b`.
    Andn,
    /// `(src, control)`: the field of `src` that the two low bytes of `control` name.
    Bextr,
    /// `(src, index)`: `src` with the bits from `index` upwards cleared.
    Bzhi,
    /// `(src, mask)`.
    Pdep,
    /// `(src, mask)`.
    Pext,
    /// `(a, b) -> (high, low)`: the unsigned product.
    Mulx,
    /// `(src, count)`.
    Shlx,
    Shrx,
    Sarx,
    /// `(src)`, rotated right by the immediate.
    Rorx(u8),
    /// `(acc: I32, data) -> I32`: CRC-32C of `data` (8, 16, 32 or 64 bits) added to `acc`.
    Crc32,
    /// `(a, b, carry: I8) -> (sum, carry_out: I8)`, 32 or 64 bits.
    Adcx,
    Adox,
    /// `(address) -> value`: a load with the bytes reversed (16, 32 or 64 bits).
    MovbeLoad,
    /// `(address, value)`: a store with the bytes reversed.
    MovbeStore,
    /// `(dst, state, key) -> I8`, the addresses of 16 bytes: one AES round.
    Aesenc,
    Aesenclast,
    Aesdec,
    Aesdeclast,
    /// `(dst, state)`: the inverse of `MixColumns`.
    Aesimc,
    /// `(dst, state)` with the round constant.
    Aeskeygenassist(u8),
    /// `(dst, a, b)`: the carry-less product of the two quadwords that the immediate picks.
    Pclmulqdq(u8),
}

impl X86Inst {
    /// Whether the instruction has a form for operands of type `ty` (the source of `crc32`).
    #[must_use]
    pub fn has_size(self, ty: Ty) -> bool {
        use X86Inst as X;

        match self {
            X::Popcnt | X::Lzcnt | X::Tzcnt | X::MovbeLoad | X::MovbeStore => {
                matches!(ty, Ty::I16 | Ty::I32 | Ty::I64)
            }
            X::Crc32 => matches!(ty, Ty::I8 | Ty::I16 | Ty::I32 | Ty::I64),
            _ => matches!(ty, Ty::I32 | Ty::I64),
        }
    }
}

/// An x86 SHA extension instruction (`sha256rnds2`, ...), the operation of an
/// [`Intrinsic::X86Sha`]. The operands are 16-byte values in memory, in the layout of the
/// instruction's `xmm` registers.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, jaic_codec::Codec)]
pub enum X86Sha {
    /// `sha1rnds4` with the function number `0..=3` (the immediate, taken modulo 4).
    Sha1Rnds4(u8),
    Sha1Nexte,
    Sha1Msg1,
    Sha1Msg2,
    /// Two SHA-256 rounds; the message words plus constants are the third source (`xmm0`).
    Sha256Rnds2,
    Sha256Msg1,
    Sha256Msg2,
}

impl X86Sha {
    /// The target feature a procedure needs to run the instruction.
    #[must_use]
    pub fn feature(self) -> &'static str {
        "sha"
    }

    /// How many source addresses the instruction takes after the destination address: two, or
    /// three for `sha256rnds2`.
    #[must_use]
    pub fn sources(self) -> usize {
        if self == X86Sha::Sha256Rnds2 {
            3
        } else {
            2
        }
    }
}

/// An Arm SHA-1, SHA-256 or SHA-512 instruction, the operation of an [`Intrinsic::ArmSha`]. The
/// operands are in the order of the C intrinsics of the Arm C language extensions
/// (`vsha256hq_u32(hash_abcd, hash_efgh, wk)`), which is the order of the instruction's registers
/// (`Vd`, `Vn`, `Vm`). Vectors are 16-byte values in memory, a scalar is 4 bytes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, jaic_codec::Codec)]
pub enum ArmSha {
    /// `(abcd, e: scalar, wk)`: four SHA-1 rounds with the choose, parity and majority functions.
    Sha1c,
    Sha1p,
    Sha1m,
    /// `(x: scalar)`: `x` rotated left by 30.
    Sha1h,
    Sha1su0,
    Sha1su1,
    /// `(abcd, efgh, wk)`: four SHA-256 rounds, the new `abcd`.
    Sha256h,
    /// `(efgh, abcd, wk)`: the new `efgh`.
    Sha256h2,
    Sha256su0,
    Sha256su1,
    /// SHA-512: two rounds on `u64` pairs.
    Sha512h,
    Sha512h2,
    Sha512su0,
    Sha512su1,
}

impl ArmSha {
    /// How many source addresses the instruction takes after the destination address.
    #[must_use]
    pub fn sources(self) -> usize {
        match self {
            ArmSha::Sha1h => 1,
            ArmSha::Sha1su1 | ArmSha::Sha256su0 | ArmSha::Sha512su0 => 2,
            _ => 3,
        }
    }

    /// The target feature a procedure needs to run the instruction: `sha2` for SHA-1 and
    /// SHA-256, `sha3` for SHA-512.
    #[must_use]
    pub fn feature(self) -> &'static str {
        match self {
            ArmSha::Sha512h | ArmSha::Sha512h2 | ArmSha::Sha512su0 | ArmSha::Sha512su1 => "sha3",
            _ => "sha2",
        }
    }
}

/// Built-in operations with backend-specific implementations.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, jaic_codec::Codec)]
pub enum Intrinsic {
    /// `(dst, src, size)`.
    Memcpy,
    /// `(dst, byte, size)`.
    Memset,
    /// `(a, b, size) -> I16`: -1, 0 or 1.
    Memcmp,
    /// (ptr, old, new) -> (success, `old_value`); width from operand type.
    CompareAndSwap,
    /// `(ptr, width) -> value`: an atomic load with the memory order of the payload (`ORDER_*`).
    /// `width` is the operand size in bytes (1, 2, 4 or 8), as for `CompareAndSwap`.
    AtomicLoad(u8),
    /// `(ptr, value, width)`: an atomic store with the memory order of the payload.
    AtomicStore(u8),
    /// `(ptr, width) -> value`: a load the optimizer neither removes, merges nor reorders
    /// against other volatile accesses (a device register). `width` is 1, 2, 4 or 8 bytes.
    VolatileLoad,
    /// `(ptr, value, width)`: a store with the same guarantees as `VolatileLoad`.
    VolatileStore,
    /// `(ptr, value, width) -> previous value`: an atomic read-modify-write, `*ptr = op(*ptr, value)`.
    AtomicRmw(AtomicOp, u8),
    /// `(ptr, old, new, width) -> (success, previous)`: a compare-exchange with the success and
    /// failure memory orders of the payload.
    AtomicCas(u8, u8),
    /// Stops in an attached debugger.
    DebugBreak,
    /// Abort with a runtime error. An optional `i64` operand says why (`CheckReason`), for the
    /// message (native code reports it through `Program::check_failed` when it has one).
    Trap,
    /// (index: s64, count: s64): trap unless `0 <= index < count`.
    BoundsCheck,
    /// (reason: `CheckReason`, a: s64, b: s64, fatal: I8): a runtime check failed (`check_message`).
    /// Fatal stops the program; otherwise it is reported as a warning and the program goes on.
    /// Native code reports through `Program::check_failed` at the current `Inst::Loc`.
    CheckFailed,
    /// (ptr: *u8, count: s64, `to_stderr`: bool): compile-time `write_string`.
    CompilerWrite,
    Sqrt,
    Sin,
    Cos,
    Floor,
    Ceil,
    Round,
    Trunc,
    Fabs,
    /// `(a, b, c) -> a * b + c` with a single rounding (`F64`; `#asm` FMA instructions).
    Fma,
    /// Return address / frame queries used by stack traces.
    ReturnAddress,
    /// Read the cycle counter (`rdtsc`).
    CycleCounter,
    /// Real x86 RDTSC (I64), or RDTSCP (I64 timestamp, I32 `IA32_TSC_AUX`).
    X86Timestamp {
        aux: bool,
    },
    /// One hardware attempt: (value: width, carry: I8). Width is I16/I32/I64.
    X86Random {
        /// `rdseed` rather than `rdrand`.
        seed: bool,
        width: Ty,
    },
    X86Fence(X86Fence),
    /// `(dst, a, b)` or, for `sha256rnds2`, `(dst, a, b, wk)`, all addresses of 16 bytes -> I8:
    /// when the backend can run the SHA extension instruction here (the flag says an `#asm SHA`
    /// block names it, or the target or the function's `#target_features` has it) it stores the result of `op` on
    /// `a`, `b` (and `wk`) at `dst` and gives 1. Otherwise it stores nothing and gives 0, and
    /// the caller computes the result with ordinary operations. The interpreter always gives 0.
    X86Sha(X86Sha, bool),
    /// The x86-64 instruction an `#asm` block names, with the operands of its `X86Inst` and the
    /// operand size. The 16-byte ones (`Aesenc` to `Pclmulqdq`) give an I8 like `X86Sha`: 1 when
    /// they ran, 0 in the interpreter, which leaves the result to ordinary operations.
    X86Inst(X86Inst, Ty),
    /// `(dst, a, ..)`: the addresses of the destination and of `op.sources()` operands -> I8,
    /// like [`Intrinsic::X86Sha`] for an Arm SHA instruction: 1 when it ran, 0 when the backend
    /// or the function's features lack it (the caller then computes the result).
    ArmSha(ArmSha),
    X86Pause,
    /// One memory-address argument; a cache hint, not a data load or memory fence.
    X86Prefetch(X86Prefetch),
    /// `(leaf: I32, subleaf: I32) -> (eax, ebx, ecx, edx): I32`, real x86-64 CPUID.
    CpuId,
    /// `(index: I32) -> (edx, eax): I32`, real XGETBV; preserves flags.
    /// Interpreter execution validates XSAVE/OSXSAVE and optional index-1 support.
    X86Xgetbv,
    Pause,
    /// `(value) -> value`: the value, hidden from the optimizer (`black_box`). Native code is an
    /// empty inline assembly that takes the value in a register and gives it back, so nothing
    /// folds through it and the work behind it stays; no instruction is emitted.
    BlackBox,
    /// `(ptr)`: the memory at the address is read and written by code the optimizer cannot see
    /// (`black_box` of an aggregate, which the caller copied to a fresh stack slot first).
    BlackBoxMemory,
    /// `(number, a1..a6) -> raw result`, all `I64`: a Linux x86-64 system call (`#asm` `syscall`).
    /// The result is the kernel's raw return value, `-errno` on failure. Native code issues the
    /// `syscall` instruction; the interpreter calls the host's `syscall` on Linux x86-64 and the
    /// sandbox refuses it with `-EPERM`.
    Syscall,
    /// Bit counting used by `#asm` lowering: (x, bits) -> count, same width as `x`.
    /// `Ctlz`/`Cttz` return `bits` for a zero input.
    Popcount,
    Ctlz,
    Cttz,
    /// (x, bits) -> x with its bytes reversed.
    Bswap,
    /// 1 when executing at compile time (`#compile_time`).
    IsCompileTime,
    /// `(args) -> Type`: `#dynamic_specialize` site `.0` (`Compiler::check_dynamic_specialize`),
    /// its arguments stored at `args`. Only compile-time code runs it.
    DynamicSpecialize(u32),
    /// `(a, b, width_bytes) -> bool`: 1 when the signed (`S`) or unsigned (`U`) operation does not
    /// fit in `width_bytes` bytes. Used by arithmetic overflow checks.
    SAddOverflow,
    UAddOverflow,
    SSubOverflow,
    USubOverflow,
    SMulOverflow,
    UMulOverflow,
    /// `(a: I64, b: I64) -> (high: I64, low: I64)`: the full 128-bit product of two unsigned
    /// 64-bit integers. One widening multiply on native targets.
    MulWide,
    /// Operations on a float wider than `float64` (`float128`, or C's x87 `long double`), on
    /// values in memory; see `WideOp` for the operands.
    Wide(WideOp, WideFloat),
    /// Operations on `s128` (`true`) or `u128` (`false`), on values in memory; see `WideIntOp`
    /// for the operands.
    WideInt(WideIntOp, bool),
    /// `(dst, table, indices)`, all addresses of bytes; the payload is the width in bytes (16, 32
    /// or 64). Per 16-byte block of `indices`: `dst[i] = idx[i] < 16 ? table[idx[i]] : 0`, for
    /// every index 0..255, whatever the target.
    ByteLookup(u8),
    /// `(src) -> I64`; the payload is the width in bytes (16, 32 or 64). Bit i of the result is the
    /// top bit of byte i (`pmovmskb`).
    SignMask(u8),
    /// `(a, b, len_a: I32, len_b: I32) -> (result: I32, b_ends: I8, a_ends: I8)`: the SSE4.2
    /// string compare with control byte `.0` of the 16 bytes at `a` and `b`, with the explicit
    /// lengths when `.1` (otherwise each string ends at its first zero element and the lengths are
    /// ignored). See `ir::string_compare` for the results.
    StringCompare(u8, bool),
    /// `(fiber, stack: *u8, size: s64, entry, data)`: prepare the `Fiber_Context` at `fiber` so
    /// that the first `FiberSwitch` to it calls the `#c_call` procedure `entry(data)` on the
    /// `size` bytes of memory at `stack`. `entry` must never return.
    FiberInit,
    /// `(from, to)`: save the running fiber's registers and stack pointer in the `Fiber_Context`
    /// at `from`, and continue the one at `to`. Returns when something switches back to `from`.
    FiberSwitch,
    /// `(fiber)`: the context at `fiber` will not be used again; release what the backend keeps
    /// for it (nothing in native code).
    FiberFree,
}

/// Operations on the floats kept in memory (`float16`, `float128`, x87 `long double`). `dst`, `a`
/// and `b` are addresses of values of the format; scalar operands and results are ordinary
/// registers.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, jaic_codec::Codec)]
pub enum WideOp {
    /// (dst, a, b)
    Arith(WideArith),
    /// (dst, a)
    Neg,
    /// (a, b) -> I8; one of the `F*` comparisons.
    Cmp(CmpOp),
    /// (dst, F64 x)
    FromF64,
    /// (dst, F32 x)
    FromF32,
    /// (dst, I64 x)
    FromS64,
    FromU64,
    /// (a) -> F64
    ToF64,
    /// (a) -> F32
    ToF32,
    /// (a) -> I64, truncating toward zero
    ToS64,
    ToU64,
    /// (dst, a), `a` the address of an `s128` or `u128`
    FromS128,
    FromU128,
    /// (dst, a), `dst` the address of an `s128` or `u128`; toward zero, saturating, NaN is 0
    ToS128,
    ToU128,
    /// (dst, a), `dst` the address of a `float16`: `a` rounded to nearest, ties to even
    ToF16,
}

/// Operations on 128-bit integers. `dst`, `a` and `b` are addresses of 16-byte values; scalar
/// operands and results are ordinary registers. The semantics are `crate::int_arith`'s at 128
/// bits: `+ - *` wrap, a shift by 128 or more gives 0 (or the sign for a signed right shift),
/// `MIN / -1` wraps. A division by zero is the caller's to rule out: sema checks first.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, jaic_codec::Codec)]
pub enum WideIntOp {
    /// (dst, a, b)
    Arith(crate::int128::Arith),
    /// (dst, a, I64 amount)
    Shl,
    /// (dst, a, I64 amount): arithmetic for `s128`, logical for `u128`
    Shr,
    /// (dst, a)
    Neg,
    /// (dst, a)
    Not,
    /// (a, b) -> I8; `Eq`, `Ne`, or an ordering whose signedness matches the type.
    Cmp(CmpOp),
    /// (a, b) -> I8: whether `Add`, `Sub` or `Mul` overflows the type.
    Overflows(crate::int128::Arith),
    /// (dst, I64 x), sign- or zero-extending
    FromS64,
    FromU64,
    /// (a) -> I64: the low 64 bits
    ToI64,
    /// (dst, F64 x) / (dst, F32 x): toward zero, saturating, NaN is 0
    FromF64,
    FromF32,
    /// (a) -> F64 / (a) -> F32, rounded to nearest
    ToF64,
    ToF32,
}

/// The target of a call.
#[derive(Clone, Debug, Hash, jaic_codec::Codec)]
pub enum Callee {
    Func(FuncId),
    Foreign(ForeignId),
    /// Indirect call through a procedure pointer with the given signature.
    Indirect(Val, Box<Sig>),
}

/// A lowered call signature (scalar parameter/result classes).
#[derive(Clone, PartialEq, Eq, Hash, Debug, jaic_codec::Codec)]
pub struct Sig {
    pub params: Vec<Ty>,
    pub returns: Vec<Ty>,
    /// Calling convention.
    pub conv: Conv,
    /// C variadic. A call site appends its variadic arguments' classes to `params`; the first
    /// `c_fixed` are the declared parameters (Apple arm64 passes the rest on the stack).
    pub c_varargs: bool,
    pub c_fixed: u32,
    /// Per-parameter C ABI aggregate descriptions (for by-value structs in C calls).
    pub c_abi: Option<Box<CAbi>>,
}

impl Sig {
    /// Whether the C ABI passes or returns an aggregate by value.
    pub fn has_c_aggregates(&self) -> bool {
        self.c_abi.as_deref().is_some_and(CAbi::has_aggregates)
    }

    /// The index of the out-pointer of a memory-class result: the last declared parameter, so
    /// before any variadic argument a call site appended.
    pub fn out_index(&self) -> usize {
        let end = if self.c_varargs {
            self.c_fixed as usize
        } else {
            self.params.len()
        };
        end.wrapping_sub(1)
    }
}

/// C ABI facts for aggregates passed by value to/from foreign code. Index i
/// describes IR parameter i: `Some(layout)` means the IR passes a pointer to
/// an aggregate that the C ABI passes by value.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default, jaic_codec::Codec)]
pub struct CAbi {
    /// One entry per IR parameter.
    pub params: Vec<Option<AggLayout>>,
    /// The single C return value is an aggregate returned through the last IR param (out-pointer).
    pub ret: Option<AggLayout>,
    /// The aggregate result is returned through a hidden result pointer whatever its
    /// size (`#cpp_return_type_is_non_pod`).
    pub ret_indirect: bool,
    /// The hidden result pointer comes right after the first argument, the object of a
    /// Microsoft C++ member function, instead of before every argument.
    pub ret_after_this: bool,
    /// How the caller extends each IR parameter to the register's width, on targets whose C ABI
    /// has the caller do it (s390x, 64-bit PowerPC). Empty, or `None` for a parameter that
    /// needs none.
    pub extend: Vec<Option<Extend>>,
    /// How the callee extends a narrow integer result.
    pub ret_extend: Option<Extend>,
}

/// How a narrow integer is widened to fill a register: by its sign for a signed type, with
/// zeros for an unsigned one.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, jaic_codec::Codec)]
pub enum Extend {
    Sign,
    Zero,
}

impl CAbi {
    /// Whether any parameter or the result is an aggregate the C ABI passes by value.
    pub fn has_aggregates(&self) -> bool {
        self.ret.is_some() || self.params.iter().any(Option::is_some)
    }
}

/// The size, alignment and scalar fields of an aggregate.
#[derive(Clone, PartialEq, Eq, Hash, Debug, jaic_codec::Codec)]
pub struct AggLayout {
    pub size: u64,
    pub align: u64,
    /// The largest alignment of a member, without the struct's own `#align`: AAPCS (Linux arm64
    /// and 32-bit ARM) places arguments by this one.
    pub member_align: u64,
    /// Flattened scalar fields: (offset, class).
    pub fields: Vec<(u64, Ty)>,
}

/// A call instruction: `results` receive the values the callee returns.
#[derive(Clone, Debug, Hash, jaic_codec::Codec)]
pub struct CallInst {
    pub results: Vec<Val>,
    pub callee: Callee,
    pub args: Vec<Val>,
    /// `inline f()` or `no_inline f()`: what the call itself asks, over the procedure's own
    /// `Func::inline`.
    pub hint: super::InlineHint,
}

/// An intrinsic instruction: `results` receive the values the operation yields.
#[derive(Clone, Debug, Hash, jaic_codec::Codec)]
pub struct IntrinsicInst {
    pub results: Vec<Val>,
    pub op: Intrinsic,
    pub args: Vec<Val>,
}

/// One instruction of a block. Most define the value named `dst`.
#[derive(Clone, Debug, Hash, jaic_codec::Codec)]
pub enum Inst {
    IConst {
        dst: Val,
        ty: Ty,
        value: u64,
    },
    FConst {
        dst: Val,
        ty: Ty,
        value: FloatBits,
    },
    Bin {
        dst: Val,
        op: BinOp,
        ty: Ty,
        a: Val,
        b: Val,
    },
    Un {
        dst: Val,
        op: UnOp,
        ty: Ty,
        a: Val,
    },
    /// Result is `I8` 0/1.
    Cmp {
        dst: Val,
        op: CmpOp,
        ty: Ty,
        a: Val,
        b: Val,
    },
    Conv {
        dst: Val,
        op: ConvOp,
        from: Ty,
        to: Ty,
        src: Val,
    },
    SlotAddr {
        dst: Val,
        slot: SlotId,
    },
    GlobalAddr {
        dst: Val,
        global: GlobalId,
    },
    FuncAddr {
        dst: Val,
        func: FuncId,
    },
    ForeignAddr {
        dst: Val,
        foreign: ForeignId,
    },
    Load {
        dst: Val,
        ty: Ty,
        addr: Val,
    },
    Store {
        ty: Ty,
        addr: Val,
        value: Val,
    },
    /// `dst = base + offset` (bytes). Only LLVM consumes the provenance hint.
    PtrAdd {
        dst: Val,
        base: Val,
        offset: Val,
        /// Frontend proof that the result stays within the base allocation (or one past).
        inbounds: bool,
    },
    /// Copy `size` bytes (non-overlapping).
    Copy {
        dst: Val,
        src: Val,
        size: u64,
    },
    /// Zero `size` bytes.
    Zero {
        dst: Val,
        size: u64,
    },
    /// An element-wise vector operation on vectors in memory: reads the lanes `spec` describes
    /// at `a` and `b`, and writes the result's `spec.bytes()` bytes at `dst`. Every operand is
    /// read before anything is written. `b` is `a` for an operation of one vector, and for
    /// `Splat` both are the scalar value itself. Neither alignment nor non-overlap is assumed.
    /// Only `ir::use_vector_ops` makes these, for a backend whose `Capabilities` have them.
    Vector {
        spec: super::LaneSpec,
        dst: Val,
        a: Val,
        b: Val,
    },
    /// Boxed, like `Intrinsic`, so the common instructions stay small (an `Inst` is 24
    /// bytes instead of 120), which matters for IR memory and for the interpreter's cache use.
    Call(Box<CallInst>),
    Intrinsic(Box<IntrinsicInst>),
    /// Source line marker for debug info and runtime error locations. `scope` indexes
    /// `FuncDebug::scopes` (0: the procedure itself, and always 0 without debug info).
    Loc {
        line: u32,
        col: u32,
        /// Index into `Program::file_paths`.
        file: u32,
        scope: u32,
    },
}

// Keep instructions small: every function body is a long array of them.
#[cfg(target_pointer_width = "64")]
const _: () = assert!(std::mem::size_of::<Inst>() <= 24);

/// How a block ends.
#[derive(Clone, Debug, Hash, jaic_codec::Codec)]
pub enum Term {
    Jump(BlockId),
    Branch {
        cond: Val,
        then_block: BlockId,
        else_block: BlockId,
    },
    /// Integer switch: `cases` are (value, target).
    Switch {
        value: Val,
        ty: Ty,
        cases: Vec<(u64, BlockId)>,
        default: BlockId,
    },
    Ret(Vec<Val>),
    Unreachable,
}

impl Term {
    /// Calls `f` with each block this ending can go to, a target once per edge, without allocating.
    pub fn for_each_successor(&self, mut f: impl FnMut(BlockId)) {
        match self {
            Term::Jump(b) => f(*b),
            Term::Branch {
                then_block,
                else_block,
                ..
            } => {
                f(*then_block);
                f(*else_block);
            }
            Term::Switch {
                cases,
                default,
                ..
            } => {
                for c in cases {
                    f(c.1);
                }

                f(*default);
            }
            Term::Ret(_) | Term::Unreachable => {}
        }
    }

    /// The `i`th of [`Term::successors`], without collecting them.
    pub fn successor(&self, i: usize) -> Option<BlockId> {
        match self {
            Term::Jump(b) => (i == 0).then_some(*b),
            Term::Branch {
                then_block,
                else_block,
                ..
            } => match i {
                0 => Some(*then_block),
                1 => Some(*else_block),
                _ => None,
            },
            Term::Switch {
                cases,
                default,
                ..
            } => match cases.get(i) {
                Some(c) => Some(c.1),
                None => (i == cases.len()).then_some(*default),
            },
            Term::Ret(_) | Term::Unreachable => None,
        }
    }

    /// The blocks this ending can go to, a target once per edge, without allocating.
    ///
    /// ```
    /// use jaic::ir::{BlockId, Term};
    ///
    /// let ends: Vec<BlockId> = Term::Jump(BlockId(3)).successor_ids().collect();
    ///
    /// assert_eq!(ends, [BlockId(3)]);
    /// ```
    pub fn successor_ids(&self) -> impl Iterator<Item = BlockId> + '_ {
        // The switch's cases, the ends of a jump or branch, and the switch's default.
        type Ends<'a> = (&'a [(u64, BlockId)], [Option<BlockId>; 2], Option<BlockId>);

        let (cases, fixed, default): Ends = match self {
            Term::Jump(b) => (&[], [Some(*b), None], None),
            Term::Branch {
                then_block,
                else_block,
                ..
            } => (&[], [Some(*then_block), Some(*else_block)], None),
            Term::Switch {
                cases,
                default,
                ..
            } => (cases, [None, None], Some(*default)),
            Term::Ret(_) | Term::Unreachable => (&[], [None, None], None),
        };

        cases
            .iter()
            .map(|c| c.1)
            .chain(fixed.into_iter().flatten())
            .chain(default)
    }

    /// The blocks this ending can go to, a target once per edge.
    pub fn successors(&self) -> Vec<BlockId> {
        match self {
            Term::Jump(b) => vec![*b],
            Term::Branch {
                then_block,
                else_block,
                ..
            } => vec![*then_block, *else_block],
            Term::Switch {
                cases,
                default,
                ..
            } => cases
                .iter()
                .map(|c| c.1)
                .chain(std::iter::once(*default))
                .collect(),
            Term::Ret(_) | Term::Unreachable => Vec::new(),
        }
    }
}
