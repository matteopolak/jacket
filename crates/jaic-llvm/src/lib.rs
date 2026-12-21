//! LLVM backend for the jaic compiler core.
//!
//! [`emit_object`] lowers an `ir::Program` to LLVM IR and writes a native
//! object file ([`emit_objects`] splits large unoptimized builds across threads). Linking, the
//! build options and the loader for this backend as a library live in `jaic-native`, which this
//! crate re-exports so a caller that links LLVM directly needs only this one.
//!
//! `crates/jaic-llvm` translates the `jaic::ir::Program` into LLVM IR and writes object files; `crates/jaic-native` links them with the system `cc` (native linking). A release `jaic` loads `jaic-llvm` from a library beside it on the first native build (lazy backend). Optimized builds use it, and so do unoptimized ones with `-backend llvm` or that Cranelift cannot write; `-interp` uses the interpreter and `-check` only type-checks.
//!
//! ## Emitting an object file
//!
//! `emit_object` in `lib.rs`:
//!
//! 1. Builds a target machine for the host or `Options::target`. The CPU is the oldest one the triple runs on (`baseline_cpu`), not the build machine's, because release archives are built on one runner and run on others. `Build_Options.llvm_options.target_system_cpu`/`target_system_features` override it; `"native"` targets the build machine.
//! 2. `lower::lower_program` declares every function, foreign symbol and global, fills initialisers, then defines bodies.
//! 3. The module is verified (debug builds or `-dev_verify_ir`), optionally optimised with `default<On>`, and written out.
//!
//! At `-O0` the target machine uses `FastISel`, because `GlobalISel` was a third of codegen time on `AArch64`. jaic sets no process-wide LLVM options; if a bug needs one, set it once in `target_machine` and note the upstream issue.
//!
//! ### Codegen units
//!
//! `emit_objects` splits a large program into units, one LLVM context and module per thread.
//!
//! - Count: one for sanitized builds, wasm, `-emit_ir` and `output_*` options. Otherwise `-codegen_units`, else one per 5,000 IR instructions (20,000 optimised, at most 8), capped at the core count for optimised builds and at three per core (`UNITS_PER_CORE`) for unoptimised ones, so that fast cores take more units than slow ones (the optimised numbers are chosen by runtime: compile speed). A huge unoptimised program gets more units than threads (up to 64) so modules are freed as they finish and peak memory stays low.
//! - Unoptimised: functions go largest first to the least loaded unit. Optimised: divided by call graph (below).
//! - An optimised build also gets a module of code that runs only on failure, built without optimization (below).
//! - Each module defines its own functions and declares what it uses. A lookup by name (`libc_call`, `llvm.*`) must call `declare_named` first or LLVM renames the later symbol and the link fails. Internal symbols another unit uses become hidden external; use `Backend::internal_linkage` for new ones.
//! - Objects are `path`, `path.1.o`, ...; the CLI links and deletes them. `-o x.o` stays one module.
//!
//! **Dividing before the optimizer** (`partition.rs`). The optimizer is most of an `-O2` build and serial for one module, so a program of two or more units is divided first and each part runs the whole pipeline on its own thread.
//!
//! - A function or global with exactly one referrer hangs under it, and the forest is cut where a group exceeds its share. Most callers stay in their module, so single-caller inlining and constant propagation still work.
//! - A small function of another module (at most 200 IR instructions, plus a budget of 12% of the module) is copied as `available_externally` for inlining. `inline` functions are copied everywhere. Small read-only globals are copied too.
//! - The cost is a few percent more instructions in search-heavy code, none in numeric code. Raise `IMPORT_MAX` or the budget to trade compile time for inlining.
//! - `inline_cuts` stops one driver function (`main`, a test runner) from absorbing the program: past `INLINE_CAP` (4,000 estimated instructions) its largest inlinable callees are marked `noinline`.
//!
//! **Dead and cold code** (`partition::classify`). Code reached from the entry points (`main`, `#program_export`s and the check reporter) is live; the rest (procedures only compile-time code ran) is not lowered at all. Live code reached only through a procedure with the `@Cold` note, or through the check reporter every failed check calls, is cold. Cold code goes to a module of its own, written at `-O0` (no passes, `FastISel`) while the others run the pipeline; calls into it are never inlined, and the `@Cold` procedures and the check reporter are marked `cold` so the optimizer moves the calling branches out of line. An empty `main` pulled in the whole `print` machinery through `assert` (22,000 IR instructions); with `assert_helper` and the default assertion handler marked `@Cold`, 90% of that is cold. A program with less than `COLD_MIN` (2,000) cold instructions keeps them in the optimised modules. This applies when the build would be split anyway: not for `-codegen_units 1`, sanitizers, IR output or wasm.
//!
//! **Splitting after the optimizer** (`split.rs`). A program too small to divide is optimised as one module, then machine code generation runs in parallel (one unit per 3,500 LLVM instructions, at most 8). The code is the same whatever the count, so the size is set by compile time (numbers in the constant's comment). `strip_body` must delete whole blocks, not instructions one at a time, or debug records land on the wrong function and LLVM crashes now and then.
//!
//! ### Lowering rules (`lower.rs`)
//!
//! - Every function has `"frame-pointer"="non-leaf"` so frame-pointer stack walks see jaic frames.
//! - On `AArch64` a Jai-convention function returning one `i8` or `i16` gets `zeroext` on the result (`lower_sig`). `FastISel` sends a function with a bare narrow result to the slow instruction selector; C-convention results stay as they are, because a C callee need not extend and the attribute would let the caller assume it did.
//! - Each IR `Val` is an SSA value; blocks are emitted so the likely successor falls through, and check failure blocks go to the end. A block whose only entry is a `Jump` is emitted inside the block of that jump: fewer blocks cost every later pass less. `Slot`s are allocas in the first block. Pointers are opaque.
//! - Integer semantics match the interpreter: division by zero traps, `INT_MIN / -1` wraps, shifts of `>= bits` give 0, float-to-int saturates.
//! - Globals are packed structs of byte runs and relocations. Every foreign call is an indirect call typed from its `Sig`.
//! - Unoptimised code inlines small copies and skips guards for constant divisors. Null checks (`ir::NullChecks`, shared with the other native backends) are skipped for an address that cannot be null (a slot, global or function, or a field of one), for a pointer an access already went through in the same block or in a block that dominates this one, and for a pointer loaded from a local variable that is known to hold one. An access at a field offset vouches for the same and larger offsets only. What each local that is only loaded and stored directly holds at the start of a block is the meet over the blocks that lead to it, found once per function, so a pointer checked before a branch, a join or a loop is not checked again inside or after it, unless some path stores another pointer to its variable. A new instruction that writes a slot, changes a pointer or lets a slot address escape must update `NullChecks::step` and the backends' calls to it. See compile speed.
//! - `Conv::C` signatures use the real C convention for aggregates: C ABI.
//! - Pointer facts come from the frontend, never from guessing:
//!   - A parameter in `Func::trusted` (the context, incoming aggregates) gets `nonnull`. Its index is mapped through the ABI plan (`lower/symbols.rs`), because a C aggregate may become several registers or disappear. User pointer parameters stay plain: Jai pointers may be null, and a Jai aggregate parameter may alias another argument, so there is no `noalias`.
//!   - A `PtrAdd` gets `inbounds` only when `ir::Builder` proved it stays inside a live stack allocation: an offset into a slot that fits, or an element address after a fixed-array bounds check. Loads, casts and raw pointer arithmetic drop the proof.
//!   - Adding a fact LLVM can rely on turns a wrong fact into undefined behaviour. Keep each one backed by a frontend guarantee and an IR test (`llvm_pointer_facts.rs`, `llvm_inbounds.rs`).
//!
//! ### Additional facts: proof boundary
//!
//! The backend deliberately does not infer `noalias`, `noundef` or `unnamed_addr` from an ABI type or a constant flag. LLVM's [attribute contracts](https://llvm.org/docs/LangRef.html#parameter-attributes) distinguish nonnull pointers, independent memory accesses and defined value bits; [address insignificance](https://llvm.org/docs/LangRef.html#global-variables) is a separate promise. A violated promise can invalidate otherwise valid source programs.
//!
//! | Proposed fact | Current producer and reason it is insufficient |
//! | --- | --- |
//! | `noalias` on return storage | `lower::control::call` gets the output pointer from `args[sig.out_index()]`, including C `sret`; it does not allocate it. A callee-wide promise needs all entry paths, forwarded slots, exports and indirect callers audited for overlap. |
//! | `noalias` on aggregate parameters | Jai aggregates arrive as pointers and may alias another argument (`llvm_pointer_facts.rs` exercises mutation). C `Passing::Indirect` copies into `call_temp`, but that is a call-site storage fact, not a proof for every declaration or exported definition. Pointers inside the copied value can still alias. `Passing::ByVal` already carries its own ABI semantics. |
//! | `noundef` on scalars | `call_temp` rounds aggregate scratch up to 16 bytes. Register marshalling copies only the aggregate's size and loads ABI pieces from that scratch. Bytes of padding can therefore become bits of a scalar value. Scalar type alone does not prove initialized bits; foreign results, uninitialized source values and joins also need proofs. |
//! | `unnamed_addr` on constants | `lower::symbols::global` maps `Global::read_only` to `constant`, while preserving symbols and relocations. Read-only storage can still have an observable address. Strings, exported globals and relocations need an address-use analysis before merging or duplication is safe. |
//! | Whole-program `FunctionAttrs` | `emit_module` lowers each planned shard and runs its pipeline there. There is no whole LLVM module before the frontend partition. Running inference there requires another lowering or a lower-once/split design, not inserting a pass into `partition.rs`. |
//!
//! These are stop conditions for blanket annotations, not claims that every narrower fact is impossible. Keep the existing conservative facts until a complete producer/ABI/call-path proof and a repeatable runtime benefit justify an extension. Add positive and negative IR/execution regressions before changing emission. A sanitizer pass does not prove an LLVM attribute sound.
//!
//! A bounded game2d FunctionAttrs-only control compared one whole module with 30 default shards. Of 2,996 unambiguous common function names, 90 had a syntactically added function-group attribute unique to the whole-module run, and 38 unique to a shard run. The inputs also differed in linkage; parameter/return attributes were not counted, and different memory-effect strings do not establish a strength ordering. No same-pipeline runtime, compile-time or attribute-transfer effect was validated, so this does not justify a whole-program inference stage.
//!
//! ### SIMD lowering (`simd/`)
//!
//! Turns `ByteLookup` and `SignMask` (intrinsics) into the best instruction the target has, with the same result everywhere. `x86.rs` uses `pshufb` (SSSE3/AVX2/AVX-512BW), `aarch64.rs` uses NEON `tbl1`, `wasm.rs` swizzle, and `generic.rs` is the fallback and reference. Each dispatch tries backends in order; a backend returns `Ok(false)` if it does not apply. `Target::resolve` reads the real CPU name and feature string, so `+x`/`-x` features work. SVE has no backend yet.
//!
//! `X86Sha` (the x86 SHA instructions of `#asm` and `Extensions/SIMD`) and `ArmSha` (`aarch64.rs`, `llvm.aarch64.crypto.*`, with the `sha2` and `sha3` features) tries `x86::sha` with the function's own target: `Target::extended` applies the procedure's `#target_features` to the machine's, so a procedure with `sha` gets `llvm.x86.sha*` and any other gets `0`, which makes the caller compute the result (#asm).
//!
//! `StringCompare` (the SSE4.2 string compares of `#asm`) lowers to a call to `jaic.string_compare.<ctl>.<i|e>`, an internal helper made once per module and control byte from lane-wide vector compares. `ir::string_compare` is the reference both the helper and the interpreter follow. Keep it a call: expanded at each use, the element compares made blocks so long that LLVM's `AArch64` code layout and copy propagation passes, which grow with the square of a block's length, took minutes on a few hundred uses.
//!
//! ## Where LLVM spends its time
//!
//! Shares of the instructions LLVM executes, measured with `-time-passes` on the `-emit_ir` output of 21 programs (the examples, `benchmarks/runtime`, three library drivers and `focus`, built with `-o -codegen_units 1`; `AArch64`, LLVM 23). To repeat one:
//!
//! ```sh
//! jaic main.jai -o -codegen_units 1 -emit_ir main.ll
//! opt -passes='default<O2>' -mcpu=apple-m1 -time-passes main.ll -o main.bc
//! llc -O2 -mcpu=apple-m1 -filetype=obj -time-passes main.bc -o main.o
//! ```
//! The optimizer is 48% of the two together and code generation 52%. The front end is 9% of a whole `-o` build of `kvdb`.
//!
//! | Optimizer pass | Share | Code generator pass | Share |
//! | --- | --- | --- | --- |
//! | `InstCombine` (8 runs) | 19% | Instruction selection | 34% |
//! | Inliner | 10% | Greedy register allocator | 7% |
//! | GVN | 9% | Live `DEBUG_VALUE` analysis | 6% |
//! | SROA | 5% | Assembly printer | 5% |
//! | `SimplifyCFG` | 5% | Machine scheduler | 4% |
//! | `JumpThreading` | 4% | Loop strength reduction | 3% |
//! | `EarlyCSE`, DSE, SLP, LICM | 3% to 4% each | Live variable analysis | 2% |
//! | `IndVars`, `MemCpyOpt` | 3% each | Debug variable analysis | 2% |
//! | `CorrelatedPropagation`, `ConstraintElimination` | 2% each | `CodeGenPrepare`, register rewriter | 1.5% each |
//!
//! Builds with runtime checks (`-O2`) have the same shape: `InstCombine` 20%, Inliner 9%, SROA 6%, instruction selection 35%. Cost per instruction is flat: procedures under 50 IR instructions cost about twice as much per instruction as ones over 1,000, and none grows faster than its size.
//!
//! ### What in our IR costs
//!
//! - **Runtime checks and stack traces** (`-O2`; `-o` has neither). Without them a `kvdb` build has a third fewer instructions in code generation (instruction selection 4.0 to 2.6 billion) and the same in the optimizer, since failure blocks are small and cold. 1,987 of its 2,330 checks are null checks.
//! - **Debug information** is 10% of optimizer plus code generator instructions in `-o` builds (9.8% to 11.2% over four programs) and 64% to 69% of an object file's bytes. With line tables only, 8% to 9.5% of that is gone: variables cost most. SROA turns each `dbg_declare` into one `dbg_value` per assignment of a slot piece (`kvdb`: 3,500 declarations, 21,800 records after `-O2`). At `-O0` it is the other way round: locations are 13% of code generation and variables 1%.
//! - **Slots.** Every local is a stack slot. In `kvdb` the first SROA takes 8,700 allocas to 2,900, and the whole `-O2` pipeline takes the IR from 87,000 to 69,000 instructions.
//! - **A failure path's arguments.** `assert(ok, "bad %", x)` built its message and argument list before the test (about 30 IR instructions, several of them stores that LLVM keeps on the passing path). Temporaries a branch reads moves them.
//! - Not a cost: `nounwind` on every function (LLVM infers it; no change in instructions on `AArch64` macOS), pointer comparisons through `ptrtoint`, null checks computed on the integer address, a `zext` and `xor` for each negated flag and `getelementptr` with offset 0. Writing them the other way moved the total by 0.1%.
//!
//! ### What was removed
//!
//! - **Null checks.** A check is skipped when an access already went through the same pointer on every path to it (`ir::NullChecks`). In `kvdb` 1,986 of 2,330 checks were null checks before and 1,111 are now; the programs of the table below lose 38% to 47% of theirs. Of the 875 removed in `kvdb`, the number each rule accounts for (taken from the count with that rule switched off):
//!   - 389: an access at a field offset vouches for the same pointer at the same and larger offsets, and for the variable it was loaded from, so `p.b` then `p.c` is one check (before, only the exact address was remembered);
//!   - 439: what a local holds at the start of a block is the meet over the blocks leading to it, so a pointer checked before an `if`, after a join or ahead of a loop is not checked again in or after it;
//!   - 28: an access through the same value in a block that dominates the check;
//!   - 19 more only with two of the rules together.
//!
//!   Kept: the first access through each pointer on each path, which is nearly all of the remaining checks (a parameter, a pointer loaded from memory or a global, an index off such a base). Results of calls were under 1% of the checks left, too few for a pass of their own.
//! - **Debug information.** A lexical block that declares no variable shows a debugger what the block around it shows, so its locations use the nearest enclosing scope that declares one (`kvdb`: 2,770 blocks to 853). The variables visible at every instruction location (name, line, parameter position) and the pc ranges of every variable's scope in the object are the same before and after; at `-O0` the object's `.debug_info` is the same text, and one duplicate line-table row (same line and column, new scope) is gone. Kept, because each is something a debugger shows: the `dbg_declare` of every named variable (including `it` and `it_index`), the `dbg.addr` slot of an aggregate parameter (it keeps the parameter's address in memory for the whole procedure), and the column of every location. The `dbg_value` records SROA writes per assignment, the `epilogue_begin` rows and the type descriptions (each described once) are LLVM's or already minimal.
//!
//! Optimizer plus code generator instructions, billions, `-O2` builds with `-codegen_units 1`, before and after both changes (`-o` builds are within 0.5% either way, and `-O2` objects are 2% to 3% smaller):
//!
//! | Program | Before | After |
//! | --- | --- | --- |
//! | `kvdb` | 21.81 | 21.10 |
//! | `http_crud` | 32.99 | 31.56 |
//! | `chat` | 29.05 | 28.16 |
//! | `sitegen` | 15.52 | 15.22 |
//! | `chip8` | 20.94 | 20.44 |
//! | `basics` | 5.94 | 5.76 |
//! | `nbody` | 5.63 | 5.44 |
//! | `raymarch` | 5.86 | 5.68 |
//! | `editor` | 73.65 | 71.37 |
//! | `game2d` | 71.01 | 68.26 |
//!
//! The programs of `benchmarks/runtime` execute the same number of instructions as before (within 0.5%; `open-hash` varies by 8% between runs of one binary).
//!
//! ### The pipeline
//!
//! `-O2` runs its own list, `default<O2>` without the passes the table marks as unneeded. The table is from before it. Taking one pass at a time out of its expanded text (`-print-pipeline-passes`) changed the instructions of optimizer plus code generator, and the object size, like this (`-o`: `kvdb`, `jaison`, `chat`; `-O2`: `kvdb`, `http_crud`, `nbody`):
//!
//! | Pass removed | Instructions `-o` | Instructions `-O2` | Object size (`-o` / `-O2`) |
//! | --- | --- | --- | --- |
//! | Inliner | -23% | -16% | -30% / -13% |
//! | `InstCombine` | -12% | -1% | -10% / +2% |
//! | `FunctionAttrs` | -8% | -5% | -9% / -1% |
//! | `MemCpyOpt` | -6% | -2% | -8% / 0% |
//! | GVN, DSE | -1% to -2% | -4% | 0% to -2% |
//! | LICM, `IndVars` | -1% to -2% | -2% | 0% |
//! | Full unroll | -2% | -1% | 0% |
//! | `TailCallElim` | -1.5% | -1% | 0% |
//! | `MergedLoadStoreMotion` | +1% | -2.4% | 0% to -2% |
//! | `LoopVectorize` | -1% | -1% | +1% / 0% |
//! | SLP vectorizer | +2% | 0% | +12% / +5% |
//! | Each of about 60 others | under 1% | under 1% | |
//!
//! No pass is expensive and useless: the cheap ones are within the 0.5% noise of the measurement, and the ones above 1% change the code.
//!
//! - `TailCallElim`, Reassociate, `JumpThreading`, `CorrelatedPropagation`, SCCP and `ConstraintElimination` together are 4% of a build. Without them `calls` takes 14% more cycles and `jai-xml` executes 1.8% more instructions.
//! - The unrollers are 2% to 3%. Without them `calls` executes 5% more instructions and `jai-crypto` 3.5% more, and `sieve` takes 9% fewer cycles.
//! - `MergedLoadStoreMotion` is 2.4% of an `-O2` build and nothing of an `-o` one; the programs run the same without it.
//! - Without the loop vectorizer and its helpers (`LoopDistribute`, `LoopLoadElim`, `LoopInterchange`), which are 1% to 2%, no benchmark is slower and `nbody` and `sieve` take 14% and 12% fewer cycles on an Apple M-series CPU. Its cost model is the target's, so the result does not carry over to x86-64 and the pass stays until that is measured.
//! - `default<O1>` builds with 4% to 13% fewer instructions (code generation grows with the larger IR), but `jai-xml` executes 15% more and `nbody` takes 20% more cycles. `default<O3>` builds with 4% to 12% more and `nbody` takes 14% fewer cycles.
//! - The LLVM C API cannot remove one pass from `default<O2>`. `PassBuilderOptions` only switches vectorization, unrolling, interleaving and function merging. A smaller pipeline is a pipeline string of our own, rebuilt from `-print-pipeline-passes` for every LLVM version, for a gain under 3%. `-O2` now does this: `crates/jaic-native/src/o2.pipeline`, 0.8% fewer instructions in the optimizer for the passes it drops.
//!
//! ### The loop vectorizer on `AArch64`
//!
//! On `AArch64` the loop vectorizer interleaves a scalar loop it does not vectorize four times. The inner loop of `sieve` (`while at <= limit { flags[at] = true; at += step; }`, a stride known only at run time) then gets a division in front of it to count the trips, four address multiplies per round and a remainder loop. Most of its trips are short, so `sieve` executes 39% more instructions than with the interleaving off (7.97 M against 5.74 M on a 300,000-entry sieve, run with `qemu-aarch64 -one-insn-per-tb`, `AArch64` Linux, generic CPU). x86-64 already declines the loop. `set_vectorizer_options` (`machine.rs`) sets LLVM's `-force-target-max-scalar-interleave=1`, which `PassBuilderOptions` has no setter for; vectorized loops keep their interleaving. Instructions of the six programs of `benchmarks/runtime` on x86-64 are unchanged.
//!
//! `nbody` is different: the vectorizer lowers its instructions (2.48 M against 2.71 M with vectorization off, same scale), so the slowdown reported on Apple M-series does not show in instruction counts. With `-mcpu=apple-m1` the vectorizer picks width 2 and interleave 4 for the `for b: bodies` loop, where the generic CPU gets interleave 2. The loop divides twice per round; whether the M-series core runs two-lane divides at the rate of one, which instruction counts cannot show, is the open question. Not confirmed: the cycles of `nbody` and `sieve` on an Apple M-series CPU, because this work had no Mac, and cycles on any `AArch64` CPU, because neither the container nor `qemu` has hardware counters.
//!
//! ### Code generator settings
//!
//! - `-O0` code generation of `kvdb`: `FastISel` 2.3 billion instructions, `GlobalISel` 3.4, `SelectionDAG` 6.3. Their objects are within 3% in size.
//! - At `-O2` the machine optimization level `Less` costs the same and writes the same object as `Default`; `Aggressive` costs 4% more and writes a 1% larger one.
//!
//! ## Changing the backend
//!
//! - New IR instruction or intrinsic: `Backend::inst`/`Backend::intrinsic` in `lower.rs`, with semantics identical to `interp/mod.rs`.
//! - New architecture: an `Arch` variant and classification in `abi.rs`, plus inline-asm intrinsics in `lower.rs`.
//! - New instruction set: `Feature` variants and `cpu_features` in `simd/features.rs` with a test, then the path in the architecture file guarded by `cx.target.has(..)`, more specific first.
//! - New SIMD intrinsic: the `ir::Intrinsic` variant with sema and interpreter parts, then `generic::<name>`, a dispatch function and a call in `lower.rs`. A mistyped LLVM intrinsic fails at lowering, but one the target cannot select fails only in codegen: check with `-emit_ir` and build an object.
//! - Debug info is in `debuginfo.rs`; `lower.rs` only calls its hooks.
//! - To make a library procedure cold, give it `@Cold` after its body; the note sets `Func::cold`, read by `partition::classify`. Only mark code that runs on failure and ends the program or is otherwise never in a loop.
//! - Module-level things (a global, a constructor list) are emitted once in unit 0. A new way for lowered code to refer to another function or global must be added to `partition::references`.
//! - Testing units: CI runs `JACKET_TEST_CODEGEN_UNITS=4 cargo test -p jaic-cli --test native --test optimized_split --test debug_info --test embedded_data`. With several units `-emit_ir` writes `x.n.ll` per unit; tests reading IR must read every part (`read_ir_parts`) or pin `-codegen_units 1`. `-dev_split_units 4` forces the post-optimizer split.
//! - Windows: `#program_export` is `dllexport` (Windows). WebAssembly: foreign procedures become imports (wasm target).
//!
//! ## Options and constants
//!
//! - `-dev_verify_ir`, `-codegen_units N` (`-no_split` is 1, for whole-program optimisation), `-dev_split_units N`, `[experimental] codegen_units` in `jacket.toml`.
//! - Constants: `INSTS_PER_UNIT`, `UNITS_PER_CORE`, `OPT_INSTS_PER_UNIT`, `MAX_OPT_UNITS`, `COLD_MIN` (`emit.rs`), `INSTS_PER_UNIT`, `MAX_UNITS` (`split.rs`), `IMPORT_MAX`, `IMPORT_BUDGET_PERCENT`, `INLINE_CAP`, `INLINE_SMALL` (`partition.rs`). Measurements behind them: compile speed.
//! - `-O0..-O3`, `-emit_ir file.ll`, `-no_debug_info`, `-sanitize` (sanitizers), `-os`, `-target triple`.
//! - Building needs `llvm-sys` (or `LLVM_PREFIX`) pointing at the pinned LLVM (LLVM setup).
//!
//! ## Building and testing
//!
//! `inkwell`, the system `cc` for linking, `jaic` for the IR and `jaic::abi::Arch`. SIMD tests: `cargo test -p jaic-llvm simd`.
mod debuginfo;
mod emit;
mod llvm_c;
mod lower;
mod machine;
mod partition;
mod simd;
mod split;

pub use jaic_native::{
    Codegen, LinkInputs, LinkRequest, OptLevel, Options, SANCOV_PASS, Sanitize, WasmLink, archive,
    check_sanitizer_target, fix_malloc_zone_for_fork, link, link_failure, link_inputs, link_wasm,
    linker_not_run, used_libraries, write_dsym,
};

pub use self::emit::{emit_object, emit_objects};

/// The version of the LLVM this crate links, for the build's `Backend` line (`23.1.0`).
pub const VERSION: &str = env!("JAIC_LLVM_VERSION");

#[cfg(test)]
mod tests {
    use std::path::Path;

    use inkwell::attributes::{Attribute, AttributeLoc};
    use inkwell::context::Context;
    use inkwell::targets::TargetMachine;
    use jaic::target::Target as BuildTarget;

    use super::*;
    use crate::emit::{apply_abi_unwind_attributes, apply_codegen_attributes, unit_path};
    use crate::machine::{baseline_cpu, cpu_and_features, target_machine};

    #[test]
    fn windows_frame_functions_keep_async_unwind_tables_even_when_nounwind() {
        for triple in [
            "x86_64-pc-windows-msvc",
            "x86_64-pc-windows-gnu",
            "aarch64-pc-windows-msvc",
            "aarch64-unknown-linux-gnu",
            "arm64-apple-macosx11.0",
        ] {
            let target = BuildTarget::parse(triple).unwrap();
            let context = Context::create();
            let module = context.create_module("native_unwind_contract");
            let function = module.add_function(
                "frame_function",
                context.void_type().fn_type(&[], false),
                None,
            );
            let declaration = module.add_function(
                "foreign_declaration",
                context.void_type().fn_type(&[], false),
                None,
            );
            let block = context.append_basic_block(function, "entry");
            let builder = context.create_builder();

            builder.position_at_end(block);
            builder.build_return(None).unwrap();
            function.add_attribute(
                AttributeLoc::Function,
                context.create_enum_attribute(Attribute::get_named_enum_kind_id("nounwind"), 0),
            );
            apply_abi_unwind_attributes(&context, &module, target.arch().unwrap()).unwrap();
            apply_codegen_attributes(&context, &module, &Codegen::default(), target);
            let kind = Attribute::get_named_enum_kind_id("uwtable");
            let actual = function
                .get_enum_attribute(AttributeLoc::Function, kind)
                .map(inkwell::attributes::Attribute::get_enum_value);

            assert_eq!(actual, target.is_windows().then_some(2), "target {target}");
            assert!(
                declaration
                    .get_enum_attribute(AttributeLoc::Function, kind)
                    .is_none()
            );
        }
    }

    #[test]
    fn other_units_write_their_own_ir_files() {
        let path = Path::new("out/prog.ll");

        assert_eq!(unit_path(path, 0), path);
        assert_eq!(unit_path(path, 2), Path::new("out/prog.2.ll"));
        assert_eq!(unit_path(Path::new("prog"), 1), Path::new("prog.1"));
        assert_eq!(
            unit_path(Path::new("a.unoptimized.bc"), 3),
            Path::new("a.unoptimized.3.bc")
        );
    }

    #[test]
    fn builds_target_the_baseline_cpu_not_the_build_machine() {
        let target = |triple: &str| BuildTarget::parse(triple).unwrap();
        let linux = target("x86_64-unknown-linux-gnu");

        assert_eq!(
            cpu_and_features(None, None, linux),
            ("x86-64".into(), String::new())
        );
        assert_eq!(cpu_and_features(Some(""), None, linux).0, "x86-64");
        assert_eq!(
            cpu_and_features(None, None, target("arm64-apple-macosx11.0")).0,
            "apple-m1"
        );
        assert_eq!(
            cpu_and_features(None, None, target("aarch64-unknown-linux-gnu")).0,
            "generic"
        );
        assert_eq!(
            cpu_and_features(Some("skylake"), Some("+avx2"), linux),
            ("skylake".into(), "+avx2".into())
        );
        assert_eq!(
            cpu_and_features(None, Some("+simd128"), target("wasm64-unknown-wasi")),
            ("generic".into(), "+simd128,+bulk-memory".into())
        );
        // Bare metal runs with the MMU off, where unaligned accesses fault: strict alignment, unless
        // the build says otherwise.
        let none = target("aarch64-none-elf");

        assert_eq!(
            cpu_and_features(None, None, none),
            ("generic".into(), "+strict-align".into())
        );
        assert_eq!(
            cpu_and_features(None, Some("-strict-align"), none).1,
            "-strict-align"
        );
        let (native, features) = cpu_and_features(Some("native"), None, linux);

        assert_eq!(native, TargetMachine::get_host_cpu_name().to_string());
        assert_eq!(features, TargetMachine::get_host_cpu_features().to_string());
        // A host build (no `-target`) gets the baseline too.
        let (machine, _, target, _) = target_machine(&Options::default()).unwrap();

        assert_eq!(machine.get_cpu().to_string_lossy(), baseline_cpu(target));
    }
}
