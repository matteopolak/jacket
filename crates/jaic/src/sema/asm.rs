//! `#asm` lowering.
//!
//! Instructions lower to IR operations on the Jai variables used as operands.
//! Arithmetic and vector operations are portable; architectural queries such as
//! CPUID use explicit intrinsics and require a supported execution host/target.
//! The LLVM backend emits the real instruction for those queries.
//!
//! Model:
//! - Operands are Jai variables (read and written in place), integer
//!   immediates, `[base + index*scale +/- disp]` memory operands, and register
//!   declarations (`tmp:` / `tmp: gpr === a`). A declared `gpr` is a 64-bit
//!   local of the enclosing scope (blocks are not scopes), initialised to zero.
//!   Register pinning is accepted and ignored, except that `syscall` looks up the
//!   declared `gpr` registers pinned to its argument registers.
//! - The operation size is the `.b/.w/.d/.q` (or `.8/.16/.32/.64`, `?T`) suffix,
//!   else the size of the first Jai variable operand, else 64 bits. As on
//!   hardware, a 32-bit write zero-extends into a 64-bit register while 8- and
//!   16-bit writes merge into its low bits.
//! - Flags (CF, ZF, SF, OF) are IR values tracked while lowering one block;
//!   flags not yet set in the block read as 0. `setcc`/`cmovcc` read them.
//! - `lock_`-prefixed read-modify-write instructions on memory use a
//!   compare-and-swap loop, so they are atomic on native targets.
//! - Vector instructions (`vec` registers, SSE/AVX/AVX-512 mnemonics) are lowered
//!   lane by lane in `asm/vec.rs`.
//! - Division, string instructions, BMI1/BMI2, double shifts, CRC32 and the
//!   other less common general-purpose instructions live in `asm/scalar.rs`;
//!   mask-register (`omr`) instructions in `asm/mask.rs`.
//! - `syscall` is the one place pins matter: it reads the number and arguments from the
//!   registers pinned to `a`, `di`, `si`, `d`, `10`, `8` and `9` (unpinned ones read 0) and
//!   lowers to `Intrinsic::Syscall`.
//! - Anything else (x87, privileged and I/O instructions, ...) is a compile error naming the
//!   instruction.
//!
//! Each x64 instruction of `#asm { ... }` is parsed into an AST and lowered to ordinary IR operations on the Jai variables used as operands, so a block behaves the same in the interpreter, the browser and native code on any host CPU. The one exception is the x86 SHA extensions, which native x86-64 code runs as the instructions themselves (see SHA instructions). The user-facing summary is SIMD and `#asm`.
//!
//! Supported: general-purpose, BMI/ADX, string, division, SSE through AVX2, FMA, AES/PCLMUL, SHA, F16C, GFNI and common AVX-512 with op-mask registers. Anything else is `` unsupported #asm instruction `x` ``.
//!
//! ## Parsing and lowering
//!
//! - **Parsing** (`parser/asm.rs`) is mnemonic-agnostic and produces `ast::AsmBlock`: feature modifiers (`#asm AVX2 {`), then `;`-separated instructions (`mnemonic[.size|?size] operands`) or declarations and pins (`x: gpr;`, `t: gpr === a;`).
//! - **Lowering** is split by family; `asm_inst` (`sema/asm.rs`) tries `lookup_op` (integer core), `asm_scalar_inst` (division, BMI/ADX, string ops, CRC32), `asm_mask_inst`, then `asm_vec_inst` (falling back to `simd::lookup_simd`).
//! - **Registers** are not modelled. Variables are read and written in place through their stack slots. Declared registers are zero-initialised locals that only mean something inside their block. Classes: `gpr`, `vec` (64 bytes), `str`, `omr`/`kmask`.
//! - **Operation size**: suffix (`.b/.w/.d/.q`, `?T`), else the first Jai variable operand's size, else 64. 32-bit writes zero-extend; 8/16-bit writes merge.
//! - **Implicit registers are explicit operands**: `mul hi, lo, src` is `hi:lo = lo * src`; `div hi, lo, d` is `lo = hi:lo / d`, `hi = remainder`; `rep_movs.q di, si, c` copies `c` elements; `cmpxchg16b d, a, [mem], c, b` compares `d:a` and stores `c:b`.
//! - **Flags** CF/ZF/SF/OF/PF are IR values tracked per block (unset reads as 0). Division traps on zero or overflow like hardware.
//! - **Atomics**: `lock_` read-modify-write and `xchg` on memory use a compare-and-swap loop. `lock_ cmpxchg16b` is atomic only against other `lock_ cmpxchg16b`, since the IR has no 128-bit CAS.
//! - **Vectors**: each instruction runs lane by lane into a scratch buffer, so aliasing works. Width: `.x/.y/.z` suffix, else 32 in an AVX block, 64 with AVX-512, otherwise 16.
//! - **Masks**: `dst: &k` (merge) / `&*k` (zero) apply after the instruction.
//! - **`syscall rcx_out:, r11_out:, rax_inout`** is the Linux x86-64 system call; argument registers are pinned to `di`, `si`, `d`, `10`, `8`, `9`.
//!
//! ### Not supported
//!
//! x87, `push`/`pop`, `call`/`jmp`, `int n` other than 3 (no stack pointer or labels), I/O and privileged instructions, AVX-512 `getexp/getmant/scalef/fpclass/range/reduce`, BF16/FP16, SHA-512/SM3/SM4, AMX. Add them as `VOp`s when a program needs one.
//!
//! Known differences from hardware: `rcp*/rsqrt*` are exact; single-precision FMA rounds twice in rare cases; MXCSR is not modelled (round to nearest, no exceptions); `cpuid`/`xgetbv` report no features, so runtime dispatch picks the baseline path.
//!
//! ## Adding instructions
//!
//! - Integer instruction: an `Op` in `lookup_op` plus an arm in `asm_inst`, or an `XOp` in `scalar.rs` for implicit operands or loops. Reuse `asm_read`/`asm_write`, `rmw_begin`/`rmw_end`, `asm_alu`.
//! - Op-mask instruction: a `KOp` in `mask.rs`. Vector instruction: a `VOp` in `vec.rs`, or a row in `lookup_simd`'s tables. Condition code: `Cond`, `lookup_cond`, `eval_cond`.
//! - Editor catalog (`sema/asm/catalog.rs`): each new variant needs arms in its feature, forms and description matches; catalog tests fail if a spelling the lookups accept is missing.
//! - Tests: add a case to the matching `tests/compiler/regressions/asm-*.jai`. Record expected values from real hardware (an x86-64 C program, or Rosetta with `ROSETTA_ADVERTISE_AVX=1`), not from the implementation.
//! - Gotchas:
//!   - A value defined inside a loop or CAS retry is valid only after the loop exit dominates it; keep loop-carried values in stack slots.
//!   - IR `select` evaluates both arms, so clamp before a float-to-int conversion (out-of-range is poison in LLVM).
//!   - x86 masks shift counts first (`& 31`/`& 63`); IR shifts are total, so only the masking is needed.
//!
//! ## Feature modifiers
//!
//! Feature modifiers after `#asm` are checked against `FEATURES` in `sema/asm.rs`. `AVX*` picks the default vector width (256, `AVX512*` 512) and `SHA` enables the SHA instructions below. The others change nothing. `#if CPU == .X64` selects fallbacks as usual.
//!
//! ## SHA instructions
//!
//! `sha1rnds4`, `sha1nexte`, `sha1msg1`, `sha1msg2`, `sha256rnds2`, `sha256msg1` and `sha256msg2` lower to an `ir::Intrinsic::X86Sha` that takes the addresses of the destination and the sources and returns whether the backend ran the instruction. A zero result sends the code through the ordinary operations that compute it, so the same block works in the interpreter (which always returns zero), on other architectures and where the instructions are not allowed.
//!
//! - A block that names `SHA` (`#asm SHA { ... }`) adds `sha` to its procedure's target features, as `#target_features "sha"` does. The program checks that the CPU has SHA-NI (`cpuid`, leaf 7 `ebx` bit 29) before it calls such a procedure; on a CPU without it the instruction faults.
//! - LLVM builds emit `llvm.x86.sha*` in a procedure with the `sha` feature, and in every procedure when the build targets a CPU that has it (`znver1` and later, `goldmont`, `icelake-client`, ...) or has `+sha` in its feature string. `simd/x86.rs` holds the lowering.
//! - Cranelift builds call a small helper holding the instruction (`jaic.sha256rnds2`, ...; `x64_sha` in `jaic-native/src/machine_code.rs`) from a procedure with the `sha` feature.
//! - Cranelift on arm64 does the same with `a64_sha`; the arm instructions need `sha2` (`sha3` for SHA-512) in the procedure's features.
//! - TPDE builds always compute the instructions with ordinary operations.
//!
//! Arm's SHA-1, SHA-256 and SHA-512 instructions have no `#asm` syntax, since `#asm` is x64 only. `Extensions/SIMD` offers them, and the x86 ones, as procedures: they are `#intrinsic` declarations (`x86_sha256rnds2`, `arm_sha256h`, ...) that map to `Intrinsic::X86Sha` and `Intrinsic::ArmSha` (`sema/calls/intrinsics.rs`), and the procedure computes the result in Jai when the intrinsic returns false.
//!
//! ## Related code and tests
//!
//! `ir` intrinsics (`CompareAndSwap`, `Popcount`, `Fma`, ...), `sema::calls`, `interp` and `jaic-llvm`. Tests: `tests/compiler/regressions/lang-asm.jai` and `asm-*.jai`; the SHA instructions are checked in the object by `jaic-llvm/tests/x86_sha.rs` and `jaic-cranelift/tests/x86_sha.rs`, which build `tests/compiler/semantics/x86-sha.jai` (no test machine needs SHA-NI).
use self::features::FEATURES;
use self::helpers::{
    bin, bit_intrinsic, bits, cmp, flag_not, flag_or, flag_xor, is_neg, is_zero, konst, ptr_of,
    resize, select, wide_mul,
};
pub(super) use self::model::AsmReg;
use self::model::{
    Alu, AsmArgs, AsmCtx, BitTest, Cond, Flags, Imm, Op, Opd, REG_CLASSES, ShiftKind, Site,
    lookup_op,
};
use super::lower::{FnCtx, Operand};
use super::scope::{EntityKind, Found};
use super::{Compiler, Result, ScopeId, Span, Value, err, ir};
use crate::ast::{AsmBlock, AsmInst, AsmItem, AsmMem, AsmOperand, AsmSize, Expr, ExprKind as E};
use crate::diagnostics::Code;
use crate::ir::{BinOp, CmpOp, ConvOp, Intrinsic, Ty, UnOp, Val};

mod alu;
pub mod catalog;
mod features;
mod flags;
mod helpers;
mod inst;
mod mask;
mod model;
mod operands;
mod scalar;
mod simd;
mod vec;

// Small IR helpers

/// `features` (a `#target_features` list) with `name` in it.
fn add_feature(features: Option<String>, name: &str) -> String {
    match features {
        Some(list)
            if list
                .split(',')
                .any(|f| f.trim().trim_start_matches('+') == name) =>
        {
            list
        }
        Some(list) if !list.trim().is_empty() => format!("{list},{name}"),
        _ => name.to_string(),
    }
}

impl Compiler {
    pub(super) fn check_asm(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        block: &AsmBlock,
    ) -> Result<Operand> {
        for feature in &block.features {
            if !FEATURES.contains(&feature.name.as_str()) {
                return err(
                    Code::AsmUnsupported,
                    feature.span,
                    format!("unsupported #asm feature modifier `{}`", feature.name),
                );
            }
        }

        let has = |prefix: &str| {
            block
                .features
                .iter()
                .any(|f| f.name.as_str().starts_with(prefix))
        };
        let vex = has("AVX");

        // A block that names the SHA extensions lets native code use them in this procedure;
        // that the machine has them is the program's to check (`cpuid`).
        if has("SHA") {
            f.b.func.target_features = Some(add_feature(f.b.func.target_features.take(), "sha"));
        }

        self.pr.asm_pins.clear();
        let mut cx = AsmCtx {
            scope,
            flags: Flags::default(),
            vec_width: if has("AVX512") {
                64
            } else if vex {
                32
            } else {
                16
            },
            vex,
            df: false,
            float_vars: Vec::new(),
            float_dst: None,
        };

        for item in &block.items {
            match item {
                AsmItem::Decl(decl) => self.asm_decl_item(f, &cx, decl)?,
                AsmItem::Inst(inst) => self.asm_inst(f, &mut cx, inst)?,
            }
        }

        Ok(Operand::Void)
    }
}
