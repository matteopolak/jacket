//! arm64 lowering: [`lower::A64Lower`], generic over the emitter (`Text` or the binary `Asm`),
//! for Linux, macOS and Windows.
mod arith;
mod asm;
mod checks;
pub mod intrinsics;
pub mod lower;
mod ops;
pub mod refusals;
mod runtime;
mod select;
mod vector;
mod wide;
