//! The instruction tables behind `#asm`.
//!
//! A table is the only description of its architecture's instructions: each row has the name,
//! what the instruction does, its encodings and the CPU feature of each. The editor's operand
//! forms and descriptions are derived from the row. The x86-64 integer instructions are typed
//! constants ([`x64::AluOp`], [`x64::Cond`], `x64::MOV_MR`, ...) that the rows are built from and
//! the code generator's encoder and printer (`jaic-asm`) read.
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
