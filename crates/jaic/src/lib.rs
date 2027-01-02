//! Jai compiler core.
//!
//! Pipeline: `lexer` → `parser` (→ `ast`) → `sema` (demand-driven typing into
//! the checked tree) → `ir` (lowered procedures) → `interp` (compile-time
//! execution, scripting, browser) or a native backend, `jaic-direct` or `jaic-llvm`.
//!
//! ## What keeps builds fast
//!
//! An `-O0` build is the front end (parse, sema, compile-time code), codegen (IR to machine code, one thread per unit) and the link. Optimized builds add the optimizer and split the program into modules first. `jaic -timings_raw` prints where the time went. Costs are judged in instructions executed (`tools/bench/gate.py`) and allocations (`jaic-alloc:` lines of `-timings_raw`), never in seconds.
//!
//! ### Codegen at `-O0`
//!
//! - **`FastISel`** (`use_fast_isel`, `crates/jaic-llvm/src/llvm_c.rs`): LLVM's fast instruction selector. On `AArch64`, Jai-convention `i8`/`i16` results are marked `zeroext` so `FastISel` keeps the function; C-convention results are not, because a C callee need not extend. Find fallbacks with `llc -O0 -fast-isel -fast-isel-report-on-fallback` on `-emit_ir` output.
//! - **Lazy declarations:** a codegen unit declares only the symbols it references. Look symbols up by name only after `declare_named`, and never iterate the whole program per unit.
//! - **Unit size** is 5,000 instructions (`INSTS_PER_UNIT`, `crates/jaic-llvm/src/emit.rs`), up to three units per core (`UNITS_PER_CORE`); a build with one thread keeps one unit.
//! - Direct `ld` on macOS for plain executable links, the LLVM verifier off in release (`-dev_verify_ir` turns it on), no LLVM value names, no `dsymutil` at `-O0` on macOS.
//! - Null checks are a compare and a branch to a shared helper, skipped for a pointer an earlier access already went through (`ir::NullChecks`). Constant data becomes one `const_string`. Small copies and fills in unoptimized runtime code are emitted as loads and stores, because `FastISel` turns `memcpy` into a library call.
//! - Builds and `-check` leak the LLVM objects and the `Compiler` at exit (`LeakOnExit`); `-interp` still drops them.
//!
//! ### Front end
//!
//! - Real paths are remembered (`SourceState::canon`); only paths that resolved are kept, since a metaprogram can write a file later.
//! - Dead platform branches of library files are not lexed or parsed (`lexer::lex_for_target`), and deferred procedure bodies are skipped by a byte scan for the matching `}`.
//! - Library procedure bodies, the values of constants and variables, structs, unions and enums are parsed on first use: most of the standard library a program loads is never used, and generated bindings such as `POSIX` declare tens of thousands of constants and foreign procedures. A library layout `#assert` waits in `CompileTime::parked_asserts`, unparsed, until its type is resolved.
//! - Body lowering allocates only what a body uses (`crates/jaic-cli/tests/body_allocations.rs` holds the empty program's `jaic-alloc: bodies` to a budget). A name that is not found skips the cycle report unless some item waits on a constant still being computed, and missing module names are remembered per `namespace_generation`.
//! - A conversion site measures its expression only when a suggestion needs it. A constant layout `#assert` (`size_of(T) == N` and the like) is answered without evaluating a constant (`constant_layout_condition`); anything else takes the general path. A field's builtin type name is read, not checked as an expression.
//! - A lookup from a body walks the plain body scopes without the import, `using` and pending-item checks only module and file scopes need. What a lookup from a file or module scope finds is remembered per `namespace_generation` (`caches.scope_hits`), except with the editor attached or during a re-export search. A struct scope with nothing under the name is passed over.
//! - `Tok` is 8 bytes (a kind and a four-byte payload; values live in `Literals`) and `Token`, with its span and line flag, is 24 (`lexer::tests::a_token_is_small`).
//! - **Parallel lex and parse** (`parse_ahead.rs`): workers lex and parse files while sema runs. The crawl starts with the files a compile loads first and follows only the branch of an `#if` on `OS`, `CPU` or `ARCHITECTURE` that holds for the target. Sema asks through `ParseAhead::claim(canonical path)`: a finished parse is taken and its file ids rewritten (`crates/jaic-syntax/src/ast/relocate.rs`), a parse in progress is waited for, and an unpredicted file (a computed `#load`) or any failure parses inline, which is where parse errors come from. Output matches a serial run because file ids are assigned when sema claims a file. Workers also outline each library file they read (`lexer::Outline`), which tells sema whether its module can wait (`sema/modules/deferred.rs`); they parse everything the imports lead to, waiting or not. The editor, non-native file systems and wasm parse serially. `-serial_parse` turns the workers off and `-parse_threads N` sets their number.
//! - **Name lookup:** every file of a module writes its own `#import "Basic";` into the module scope, so a scope with more than 16 imports gets an `import_plan` (`sema/scope/lookup.rs`): every filtered import and the first unfiltered import of each module, kept per `namespace_generation`. A scope's imports holding no match are remembered (`scope_misses`).
//! - **Large overload sets** should cost a call the same however many overloads there are. A struct argument at any of the first four positions narrows the set (the narrowings are intersected, and if none accepts the call every member is tried, so diagnostics are unchanged). `check_redeclared` compares a new procedure only with the entities after the last one it was compared with. `expand_interpolation` asks only members carrying `@Interpolates` (`caches.interpolating`). `crates/jaic-cli/tests/overload_resolution.rs` holds the comparisons to growth with the calls, not with the set.
//!
//! ### Interpreter
//!
//! Compile-time code is mostly standard-library code, so its cost is interpreted instructions (`-profile`). A 64-bit division or remainder by a non-zero constant is one of four ops (`SDivImm`, `SRemImm`, `UDivImm`, `URemImm`) with nothing left to decide when it runs. The loads and stores keep their checks for dead stack frames and freed heap blocks, because those report use after return or free. Compile-time code checks each block for the baton only while a second interpreted thread runs; a C thread that calls a thunk raises `Interp::baton_wanted` while it waits.
//!
//! ### Optimized builds
//!
//! - A split build lowers only what the entry points reach (`partition::classify`), so code only compile-time execution ran is skipped.
//! - Procedures with the `@Cold` note (`assert_helper`, the default assertion handler), the check reporter and what only they reach form a module written at `-O0`.
//! - The program is split before the optimizer into up to `MAX_OPT_UNITS` (8) modules of about `OPT_INSTS_PER_UNIT` (20,000) instructions, each optimized on its own thread (`crates/jaic-llvm/src/partition.rs`). `-codegen_units 1` or `-no_split` keeps whole-program optimization. One optimized module's code generation is split by size at 3,500 instructions (`crates/jaic-llvm/src/split.rs`).
//!
//! ### Code generators
//!
//! Unoptimized builds are written by `direct` (the default) or LLVM. Compare them with `python3 tools/bench/main.py compile --backends llvm,direct`.
//!
//! To hand the backend less to compile, the IR builder does the following: `Builder::iconst` defines each integer constant once per block (it remembers the last eight and forgets them at a block change), `Builder::load` reuses the value stored by an immediately preceding store to the same address and class when nothing that can write memory came between (the slot is still written so the debugger sees it), and `NullChecks::new` stops after one pass over a function without loops.
//!
//! ## Measuring and changing
//!
//! - Measure with `jaic x.jai -exe out -timings_raw`, alternating the old and new compiler over several warm runs and comparing medians. `python3 tools/bench/main.py compile` runs corpus projects and `benchmarks/compile/`; `python3 tools/bench/benchgen.py --lines 600000 --files 120 --seed 1 --out DIR` makes a large generated program.
//! - Profile sema on one thread with inlined frames: build with `CARGO_PROFILE_RELEASE_DEBUG=1` and use samply or `xcrun xctrace record --template 'Time Profiler' --launch -- jaic -check -serial_parse main.jai`.
//! - To change what the parse crawl follows, edit `Shared::collect` in `parse_ahead.rs` and keep it a guess that never changes what sema loads. `parse_ahead::tests::relocated_parse_equals_serial_parse` checks bit-exactness.
//! - Runtime performance must not regress: compare `benchmarks/runtime` and `runtime-projects` binaries built by each compiler, interleaved.
//!
//! Flags: `-codegen_units N`, `-dev_verify_ir`, `-timings_raw`, `-serial_parse`, `-parse_threads N`, and the `mimalloc` feature of `jaic-cli`. The LLVM backend links LLVM 23 through `inkwell`.

// What the compiler prints to stderr takes the build status line down first (`progress`).
macro_rules! eprintln {
    ($($arg:tt)*) => {{
        $crate::progress::before_output();
        ::std::eprintln!($($arg)*)
    }};
}

pub mod abi;
pub mod alloc_profile;
pub mod build;
pub mod builtin_keys;
pub mod c_runtime;
#[cfg(any(windows, test))]
pub(crate) mod console_text;
pub mod debug_table;
pub mod debugger;
pub mod doc_inserts;
pub use jaic_syntax::few;
pub mod fiber;
pub mod fingerprint;
pub mod format_string;
pub mod generated;
pub mod ide;
pub mod int128;
pub mod int_arith;
pub mod interp;
pub mod interpolate;
pub mod interrupt;
pub mod ir;
pub mod lang_items;
pub mod layout;
pub mod meaning;
pub mod memory_limit;
pub mod moved_modules;
pub mod parse_ahead;
pub mod platform;
pub mod pool;
pub mod priority;
pub mod procedures;
pub mod program_memory;
pub mod progress;
pub mod project;
pub mod record_build;
pub mod records;
pub mod sema;
pub mod service;
pub mod stack_trace;
pub mod stats;
pub mod suppress;
pub mod target;
pub mod target_features;
pub mod test_expectations;
pub mod test_notes;
pub mod types;
pub use jaic_syntax::wide_float;
// The front of the compiler lives in `jaic-syntax`; its modules and functions are re-exported at
// this crate's root, so the rest of the compiler (and every downstream crate) names them as before.
pub use jaic_syntax::*;

/// Sets `PWD` to the folder jaic was started in. `-interp` runs the program from its main file's
/// folder, so this is where the program learns which folder relative paths were typed in; a shell
/// may set no `PWD` (`cmd`, PowerShell), or a program that started jaic may leave a stale one.
/// Call it before anything starts a thread that could read the environment.
#[allow(unsafe_code)]
pub fn set_interpreted_working_directory(dir: &std::path::Path) {
    // SAFETY: the caller has started no thread that reads the environment; macOS's main thread
    // is blocked waiting for the compile thread.
    unsafe {
        std::env::set_var("PWD", dir);
    }
}
