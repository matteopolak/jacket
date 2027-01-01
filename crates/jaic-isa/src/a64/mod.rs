//! The arm64 instructions `#asm ARM64` takes: Arm's names, destination first.
//!
//! The encodings in [`codes`] are generated from Arm's machine-readable data; which
//! instructions there are, how they are written and what they do is written by hand here.
mod alias;
mod control;
mod describe;
mod eval;
mod float;
mod insn;
mod int;
mod mem;
mod neon;
mod table;

use std::sync::LazyLock;

pub use alias::{expand, is_alias, is_mnemonic, logical_immediate};
pub use control::*;
pub use describe::{Described, describe, described};
pub use eval::{State, flags, holds, nzcv, run};
pub use float::*;
pub use insn::{Insn, Memory, Operand, Size, Sizes};
pub use int::*;
pub use mem::*;
pub use neon::*;
pub use table::{Sem, VOp, Widen};

/// One generated encoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Code {
    /// The fixed bits.
    pub bits: u32,
    /// The bits operands go in.
    pub free: u32,
    /// The features it needs, space-separated, `FEAT_` omitted.
    pub features: &'static str,
}

/// Declares one [`Code`] constant for each line of the generated file.
macro_rules! declare {
    ($($name:ident = $bits:literal, $free:literal, $features:literal;)*) => {
        $(pub(super) const $name: super::Code = super::Code {
            bits: $bits,
            free: $free,
            features: $features,
        };)*
    };
}

pub(crate) use declare;

/// How an encoding's operands are written and where their fields go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// `d`.
    R1,
    /// `d, n`.
    R2,
    /// `d, n, m`.
    R3,
    /// `d, n, m, a`.
    R4,
    /// `d, n, m` and then optionally `lsl 3`.
    Shifted,
    /// `d, n, imm12`, the immediate optionally a multiple of 4096.
    Imm12,
    /// `d, n, imm` with a repeating bit pattern for immediate.
    LogicImm,
    /// `d, imm16` and then optionally `lsl 16`.
    MoveWide,
    /// `d, n, immr, imms`.
    Bitfield,
    /// `d, n, m, lsb`.
    Extr,
    /// `n, m, nzcv, cond`.
    CondCmpReg,
    /// `n, imm5, nzcv, cond`.
    CondCmpImm,
    /// `d, n, m, cond`.
    CondSel,
    /// Nothing.
    None,
    /// A barrier option such as `ish`.
    Barrier,
    /// `t, [n + imm]`, the immediate a multiple of the access size.
    MemScaled,
    /// `t, [n + imm]`, a signed 9-bit immediate.
    MemUnscaled,
    /// `t, [n + m]` or `t, [n + m*size]`.
    MemRegister,
    /// `t1, t2, [n + imm]`.
    Pair,
    /// `t, [n]`.
    MemBase,
    /// `s, t, [n]`.
    Atomic,
    /// `prfm op, [n + imm]`.
    Prefetch,
    /// `d, n, m` vectors.
    V3,
    /// `d, n` vectors.
    V2,
    /// `d, n, shift` vectors, shifting right.
    ShiftRight,
    /// `d, n, shift` vectors, shifting left.
    ShiftLeft,
    /// `d, n, m, byte`.
    Ext,
    /// `d, table.., indices`: the table is one to four consecutive registers.
    Table1,
    Table2,
    Table3,
    Table4,
    /// `d, n, index`: one element to all.
    DupElement,
    /// `d, gpr`: a register to all elements.
    DupGpr,
    /// `d, index, gpr`.
    InsertGpr,
    /// `d, index, n, index`.
    InsertElement,
    /// `gpr, n, index`.
    MoveElement,
    /// `d, imm8` and then optionally `lsl 8`.
    MoveImm,
    /// `d, n` vectors, the arrangement the source's and `d` a single element.
    Across,
    /// `d, n, m, a` vectors.
    V4,
    /// `d, n, m, rotation` vectors.
    Xar,
}

/// One encoding of an instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Enc {
    pub layout: Layout,
    /// The `.size` suffixes it takes.
    pub sizes: Sizes,
    pub code: &'static Code,
}

/// One mnemonic.
#[derive(Debug)]
pub struct Instruction {
    pub name: &'static str,
    pub sem: Sem,
    pub encodings: &'static [Enc],
}

static INSTRUCTIONS: LazyLock<Vec<&'static Instruction>> = LazyLock::new(|| {
    let mut all = table::INSTRUCTIONS.clone();

    all.sort_by_key(|i| i.name);
    all
});

/// Every instruction with an encoding of its own, sorted by name.
#[must_use]
pub fn instructions() -> &'static [&'static Instruction] {
    &INSTRUCTIONS
}

/// The instruction `name` spells, not counting aliases such as `cmp` (see [`expand`]).
#[must_use]
pub fn named(name: &str) -> Option<&'static Instruction> {
    let all = instructions();

    all.binary_search_by_key(&name, |i| i.name)
        .ok()
        .map(|at| all[at])
}
