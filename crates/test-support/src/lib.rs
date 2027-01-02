//! Shared helpers for the workspace's Rust tests. A dev-dependency only (`publish = false`).
//!
//! - [`tmp`]: per-test scratch directories that clean up after themselves.
//! - [`dap`]: a Debug Adapter Protocol client for tests of `-debug_compile_time`.
//! - [`determinism`]: run `jaic` under several symbol-number scrambles and compare.
//! - [`no_access`]: address space that faults on every access, for wild-pointer tests.
//! - [`program`]: put a program in place and run it at once.
//! - [`process`]: run a child process and fail with its output unless it succeeds.
//! - [`toolchain`]: find clang, `wasm-ld`, `node` and MinGW, and skip a test when one is absent.
//! - [`repo`]: paths inside the repository.
//! - [`snapshot`]: [`insta`] snapshots with machine-independent paths.
//! - [`ir`]: assertions over textual LLVM IR.
//! - [`generated`]: fixtures a generator writes at test time.
//! - [`layout`]: checks that every integration test file is compiled.
//! - [`status`]: reads the status `jaic` prints on standard error.
//! - [`terminal`]: runs a program on a pseudo-terminal and shows its final screen.
//! - [`plugin`]: a small metaprogram plugin and a program that uses it.
//! - `compiler` (feature `compiler`): compile helpers over `jaic`.
//! - `expect` (feature `compiler`): says that a program compiles, is rejected or runs.
//! - `backend` (feature `backend`): emit, link and run programs natively and as WebAssembly.
//! - `direct` (feature `direct`): build and run programs through `-backend direct`.
//! - `lsp` (feature `lsp`): language-server sessions and position helpers.
//!
//! The crate depends on `jaic` only behind features, and `jaic` dev-depends on it, so a
//! test inside `jaic`'s own `src/` (which sees a different build of `jaic` than this crate
//! links) must not use it at all: linking both builds defines the interpreter's fiber
//! routines twice, which fails on Linux. Put such a test under `crates/jaic/tests/`.
//!
//! The helpers the workspace's Rust tests share: scratch directories, toolchain lookup, child processes, IR assertions, compile and run helpers, language-server sessions, and `insta` snapshots with machine-independent paths.
//!
//! ## Modules
//!
//! | Module | Provides |
//! | --- | --- |
//! | `tmp` | `TempDir::new(label)`: a unique directory removed on drop (kept when the test panics or `JAIC_KEEP_TEST_TMP` is set). |
//! | `command` | `jaic!()` and `jaic(exe)`: the `jaic` every `jaic-cli` test starts, with the harness's flags (see Environment variables); `jaic_unflagged(exe)` for a test of the build `jaic` chooses itself. |
//! | `process` | `output`, `output_within`, `succeeded`, `run`, `checked`, `success_silent`, `success_with_stdout`: run a command, fail with its output. |
//! | `toolchain` | `command`, `host_cc`, `clang`, `wasm_ld`, `mingw_gcc`, `node`, `require`, `optional`. |
//! | `repo` | `root`, `path`, `read`, `fixture`, `stdlib`. |
//! | `ir` | assertions over textual LLVM IR. |
//! | `snapshot` | `assert_snapshot!`, `assert_snapshot_in!`, `Redactor`, `assert_generated_file`. |
//! | `generated`, `layout`, `status`, `terminal` | Generated fixtures, the test-file layout check, the status reader and the pseudo-terminal runner. |
//! | `compiler` (feature) | compile a source string or file with `jaic`. |
//! | `expect` (feature) | `Program`: compiles, is rejected with a diagnostic at a place, or runs with an output. |
//! | `backend` (feature) | native or wasm64 at O0/O2: emit, link, run. |
//! | `lsp` (feature) | language-server sessions. |
//!
//! `jaic` and `jaic-llvm` dev-depend on `test-support`, which depends on them only behind features. A test inside a crate's `src/` sees a different build of that crate and may use only the feature-less modules.
//!
//! `require(name)` fails the test when `JACKET_TEST_REQUIRE_TOOLS` is set; otherwise the test skips with a note. `optional(name)` never fails. `buildable(triple)` asks whether `jaic` can link for a target here, through the lookup `jaic` runs, and prints the note that says how to get what is missing. A freestanding program that needs compiler builtins asks `buildable_with_builtins(triple)` instead; `buildable` does not require them.
//!
//! ## Snapshots
//!
//! - `tests/lint/<rule>/bad.snap`: lint output for the case's `bad.jai`.
//! - `crates/jaic/tests/snapshots/integration__ide_facts_golden__<name>.snap`: IDE facts per fixture. Stdlib locations are written as the file alone, so editing the stdlib never rewrites them.
//!
//! `Redactor` turns absolute and Windows-style paths into repository-relative forward-slash paths. `bad.fixed.jai` files and `editors/lexicon.json` are read by other tools, so `assert_generated_file` compares and rewrites them under the same switch.
//!
//! ## Changing snapshots
//!
//! - Review: `INSTA_UPDATE=always cargo nextest run -p jailint -p jaic`, then read the diff (or `cargo insta review`).
//! - New lint case: add `bad.jai`, run with `INSTA_UPDATE=always`, review `bad.snap`.
//! - A helper used by one test belongs in that test. `crates/jacket/tests/support/installed.rs` holds the scratch directory and unpacked-archive helpers its installed-binary tests share.
//! - `jacket test` goldens (`--accept`) are a separate workflow.
//!
//! ## Environment variables
//!
//! | Variable | Effect |
//! | --- | --- |
//! | `INSTA_UPDATE` | `always` rewrites snapshots; `no` only compares. |
//! | `JAIC_ABI_CROSS` | `;`-separated `os-cpu[:clang args]` targets whose C headers the stdlib's C layouts are checked against. |
//! | `JAIC_TEST_TMPDIR` | Where `TempDir` creates directories. |
//! | `JAIC_KEEP_TEST_TMP` | Keep scratch directories. |
//! | `JACKET_TEST_CODEGEN_UNITS` | `N`: `command::jaic` starts every build with `-dev_llvm_units N -backend llvm` (the CI sweep that divides native builds). |
//! | `JACKET_TEST_BACKEND` | `NAME`: `command::jaic` starts every build with `-unoptimized_backend NAME`, so NAME writes the unoptimized builds of tests that name no `-backend`, and a build that asks for optimization (`-o`, `-O2`, a metaprogram's) stays with LLVM, as it would for a user with NAME as the default. Not with `JACKET_TEST_CODEGEN_UNITS` (that sweep is LLVM's). `jaic` never reads it; `jaic_unflagged` ignores it. The `direct-default` CI job runs the `jaic-cli` suite with `direct`. |

pub mod command;
pub mod dap;
pub mod determinism;
pub mod generated;
pub mod ir;
pub mod layout;
pub mod no_access;
pub mod plugin;
pub mod process;
pub mod program;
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
#[cfg(feature = "compiler")]
pub mod expect;
#[cfg(feature = "lsp")]
pub mod lsp;

pub use insta;
pub use tmp::TempDir;
