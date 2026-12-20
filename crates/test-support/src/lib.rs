//! Shared helpers for the workspace's Rust tests. A dev-dependency only (`publish = false`).
//!
//! - [`tmp`]: per-test scratch directories that clean up after themselves.
//! - [`dap`]: a Debug Adapter Protocol client for tests of `-debug_compile_time`.
//! - [`determinism`]: run `jaic` under several symbol-number scrambles and compare.
//! - [`no_access`]: address space that faults on every access, for wild-pointer tests.
//! - [`process`]: run a child process and fail with its output unless it succeeds.
//! - [`toolchain`]: find clang, `wasm-ld`, `node` and MinGW, and skip a test when one is absent.
//! - [`repo`]: paths inside the repository.
//! - [`snapshot`]: [`insta`] snapshots with machine-independent paths.
//! - [`ir`]: assertions over textual LLVM IR.
//! - [`plugin`]: a small metaprogram plugin and a program that uses it.
//! - `compiler` (feature `compiler`): compile helpers over `jaic`.
//! - `backend` (feature `backend`): emit, link and run programs natively and as WebAssembly.
//! - `direct` (feature `direct`): build and run programs through `-backend direct`.
//! - `lsp` (feature `lsp`): language-server sessions and position helpers.
//!
//! The crate depends on `jaic` only behind features, and `jaic` dev-depends on it, so a
//! test inside `jaic`'s own `src/` (which sees a different build of `jaic` than this crate
//! links) must not use it at all: linking both builds defines the interpreter's fiber
//! routines twice, which fails on Linux. Put such a test under `crates/jaic/tests/`.

pub mod command;
pub mod dap;
pub mod determinism;
pub mod generated;
pub mod ir;
pub mod layout;
pub mod no_access;
pub mod plugin;
pub mod process;
pub mod repo;
pub mod snapshot;
pub mod status;
pub mod terminal;
pub mod tmp;
pub mod toolchain;

#[cfg(feature = "backend")]
pub mod backend;
#[cfg(feature = "compiler")]
pub mod compiler;
#[cfg(feature = "direct")]
pub mod direct;
#[cfg(feature = "lsp")]
pub mod lsp;

pub use insta;
pub use tmp::TempDir;
