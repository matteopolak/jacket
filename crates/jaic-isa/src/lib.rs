//! The instruction tables behind `#asm`.
//!
//! A table is the only description of its architecture's instructions: each row has the name,
//! what the instruction does, its encodings and the CPU feature of each. The editor's operand
//! forms and descriptions are derived from the row. The instructions the code generator also
//! emits are typed constants and enums ([`x64::AluOp`], `x64::MOV_MR`, [`x64::Packed`],
//! [`a64::AddSubOp`], [`a64::Neon`], [`a64::Access`], ...) that its encoder and printer
//! (`jaic-asm`) read; the x86-64 rows are built from them too.
//!
//! ```
//! let paddd = jaic_isa::x64::named("vpaddd").unwrap();
//! assert_eq!(paddd.feature, "AVX2");
//! assert_eq!(paddd.forms()[0], "vpaddd dst: vec, a: vec, b: vec/mem");
//! ```
pub mod a64;
mod aes;
mod machine;
pub mod x64;

pub use machine::{Fault, Memory};

/// Scalar float precision.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Prec {
    F32,
    F64,
}
