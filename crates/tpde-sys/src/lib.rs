//! [TPDE](https://tpde.org), built from `vendor/` (see `build.rs`), and the compiler that turns the
//! flat jaic IR of [`jai`] into an x86-64 ELF object file, much faster than LLVM's own `-O0` code
//! generator. `docs/maintainers/native/tpde-backend.md` describes how jaic uses it.
#![allow(unsafe_code)]

pub mod jai;
mod sections;

pub use sections::{DebugReloc, DebugSection, RelocTarget};
