# TPDE from jaic IR (design)

A design for `-backend tpde-direct`: TPDE compiling jaic's IR itself, without the LLVM module that `-backend tpde` builds first ([TPDE backend](tpde-backend.md)). The x86-64 Linux prototype is built ([status](#prototype-status)); the rest is still design.

**Verdict: it fits.** TPDE's core is generic over an IR adaptor, and jaic's IR already has the shape it wants: values defined once, blocks with explicit terminators, no phis, stack slots as the only memory locals. The adaptor is small and needs no change to jaic's IR or front end. The work is the instruction compiler that sits on TPDE's core, which `tpde-llvm` provides for LLVM IR and which jaic IR needs its own of. It is a new backend of moderate size, not a rewrite of anything that exists.

Codegen should take about a third of the CPU time it takes today on `gen-300k` (1.11 s to about 0.35 s on one thread), because building the LLVM module and creating and dropping it are about three quarters of that time. Builds gain less, because the front end dominates them ([estimate](#estimate)).

## Prototype status

`-backend tpde-direct` builds unoptimized x86-64 Linux programs in a jaic built with the `tpde` feature, and fails, naming the construct, on anything it does not compile yet; it never hands a build to another code generator.

- **Where it is.** `crates/tpde-sys/src/jai/` (the flat module's C header, the adaptor and the x86-64 compiler, built as `tpde_jai`), `crates/tpde-sys/src/jai.rs` (the Rust view of the flat module), `crates/jaic-tpde` (checks, symbols, the lowering to the flat module) and `crates/jaic-native/src/machine_code.rs` (the x86-64 instruction routines as bytes, shared with Cranelift).
- **What it compiles.** Scalars, calls with the SysV classification of `jaic::abi` (results in memory past two registers of a class), C aggregates and `long double`s passed to and returned from C by value in both directions (register pieces, TPDE's `byval` copies, the hidden result pointer, and `st(0)` for an x87 result; `lower/c_abi.rs`), memory, the checks (null, zero, bounds, overflow), switches, atomics (load, store, read-modify-write, compare-exchange), the C library and `libm` intrinsics Cranelift calls, `llvm.*` intrinsics in the same set, the machine routines above (`cpuid`, `rdtscp`, the fences, `prefetch`, `rdrand`, `rdseed`, `syscall`), fibers, `#asm` byte lookups, `s128`/`u128` (two 64-bit halves, with the system runtime's `__multi3` family for the rest; `lower/wide_int.rs`) and x87 `long double` (machine-code helpers for arithmetic, comparisons and the `float32`, `float64` and `s64` conversions, the runtime's 128-bit routines for the others; `lower/x87.rs`). `float128` and `float16` operations are calls into `Runtime_Support`'s own routines (`stdlib/internal/soft-numbers`), as on targets whose toolchain lacks them: `-backend tpde-direct` sets `Options::soft_wide_floats` for the front end.
- **Debug information.** Line tables and one `DW_TAG_subprogram` per procedure (name, `low_pc`, `high_pc`), written by `jaic-dwarf` from where TPDE placed each function and each `Inst::Loc` (`crates/jaic-tpde/src/debug.rs`) and added to TPDE's object (`jt_add_debug`). gdb and lldb break by `file:line`, step and show backtraces (`cargo nextest run -p jaic-cli --features tpde --test debug_info tpde_direct`). Variables are not described yet: they need the frame offsets of the IR's slots from TPDE.
- **Codegen units.** The program's functions are shared among units, the largest first to the unit with the least work, one unit per 10,000 IR instructions and at most two per thread (`-codegen_units` sets the number, `-no_split` makes one). Each unit lowers, compiles and writes its own object on jaic's thread pool, with its own TPDE compiler; unit 0 also defines the data. A unit's object declares only the symbols it refers to, and only the internal functions and globals another unit uses become global and hidden, so the link costs what it costs for one object (`crates/jaic-tpde/src/units.rs`).
- **Not yet.** Runtime-sized stack allocations (variadic calls that mix spread arrays and values), `@Section`, `@Module_Asm`, the `#asm` string compares (`pcmpistri` and kin, which Cranelift lacks too), variables in debug information, and AArch64.
- **Checked.** `hello`, `matrix`, `nbody`, `calls`, `merge-sort`, `sieve`, `open-hash` and `gen-10k` build and print the same output as their LLVM, Cranelift and `-backend tpde` builds. The interpreter corpus, the native regressions, the `#asm` instruction tests, the examples and the C ABI fixtures (structs by value, aggregate shapes, variadic aggregates, `long double`) run the same as with LLVM (`cargo nextest run -p jaic-cli --features tpde --test native tpde_direct c_structs_by_value c_long_double c_variadic_calls`). Of 540 programs under `tests/compiler` and `examples`, every one that `-backend tpde` builds and runs, `tpde-direct` does too, and six more (the x86 instruction tests, `long-double-to-float16`, `wide-int-ops`).

Measured on 4 cores (a cloud container, so a few milliseconds of noise), whole build, median of 7 (wall time), without and with debug information:

| Workload | llvm | cranelift | tpde | tpde-direct |
| --- | --- | --- | --- | --- |
| `hello` | 113 / 126 ms | 98 / 104 ms | 98 / 92 ms | 90 / 89 ms |
| `matrix` | 113 / 126 ms | 91 / 105 ms | 90 / 98 ms | 84 / 90 ms |
| `nbody` | 106 / 119 ms | 92 / 99 ms | 91 / 98 ms | 86 / 95 ms |
| `gen-10k` | 178 / 211 ms | 162 / 169 ms | 150 / 157 ms | 140 / 143 ms |
| `gen-60k` | 562 / 666 ms | 458 / 500 ms | 408 / 456 ms | 365 / 408 ms |

The codegen stage (`-timings`, without debug information) on `gen-60k` takes 217 ms with LLVM, 131 ms with Cranelift, 75 ms with `-backend tpde` (about 0.26 s of CPU) and 30 ms with `tpde-direct` (about 0.10 s of CPU); on `gen-10k`, 56, 34, 22 and 10 ms. The front end, the same for all four, is most of every build. On one thread (`-threads 1`) `gen-60k` builds in 549 ms with `-backend tpde` and 419 ms with `tpde-direct`.

## How TPDE's adaptor maps onto jaic's IR

TPDE's `IRAdaptor` concept (`tpde/include/tpde/IRAdaptor.hpp`) asks for references to functions, blocks, values and instructions, ranges over them, a dense local index per value, and liveness and allocation facts. TPDE runs its own analysis (block layout, loops, liveness) from those ranges.

| TPDE asks for | From jaic IR (`crates/jaic/src/ir`) |
| --- | --- |
| functions, `funcs_to_compile`, link names, linkage | the unit's functions and the symbols they refer to, named as the LLVM path names them (exports, hidden names for symbols shared between units, foreign symbols) |
| `cur_blocks`, entry block | `Func::blocks`, reachable ones only, in reverse post-order with block 0 first, as the LLVM and Cranelift lowerings already visit them |
| `block_succs` | `Term::for_each_successor` |
| `block_insts`, `inst_operands`, `inst_results` | `Block::insts` and `Block::term`; operands from `ir::inst_vals` and `term_uses`, results the `dst` or the `results` of a call or intrinsic (several results are several values) |
| `block_phis`, `val_is_phi` | always empty, false: mutable locals are slots |
| `val_local_idx`, `cur_highest_val_idx` | `Val(i)` is `i`; slots and symbol references follow at `vals.len()` and up |
| `cur_args`, `TPDE_LIVENESS_VISIT_ARGS` | values `0..sig.params.len()`, which no instruction defines, so the analyzer visits them as arguments |
| `cur_static_allocas`, size, alignment | `Func::slots` |
| `cur_has_dynamic_alloca` | the function has an `Inst::StackAlloc` (TPDE's `alloca_dynamic`) |
| `val_parts` | one part per value: `Ty` gives its size (1, 2, 4 or 8 bytes) and bank (general or floating-point) |
| `cur_is_vararg`, byval, sret | the function's signature plan ([calls](#calling-conventions-and-results)) |
| `val_ignore_in_liveness_analysis` | true for slots and symbol references, which TPDE treats as variable references (an address it recomputes) |
| `inst_fused` | true for the instructions whose value is an alias (below) |

One pass over each function, when the adaptor switches to it, builds an alias table: the `dst` of `SlotAddr` stands for its slot's value, `GlobalAddr`, `FuncAddr` and `ForeignAddr` for one symbol-reference value per symbol, and `IConst` and `FConst` for a constant that TPDE materializes where it is used (TPDE's `ValRefSpecial`, as `tpde-llvm` does for LLVM constants) and that the encoders can take as an immediate. Those instructions are then fused, so no register holds a slot address or a constant across a function. The adaptor stores TPDE's two words of block information in arrays of its own.

The Cranelift lowering relies on the same facts (`jaic-cranelift/src/function.rs`: "each `Val` is one Cranelift `Value` used directly wherever it is needed"), which is why that backend needs no variables or block parameters, and why this one needs no phis.

## Instruction selection

TPDE selects instructions with encoders that `tpde-encodegen` derives from C: `tpde-llvm/src/encode_template.c` is compiled to bitcode by LLVM's clang and turned into `EncodeCompiler`, a C++ mixin with one function per snippet (`encode_addi32`, `encode_loadi8_zext`, `encode_f64toi32`, `encode_atomic_add_u32_seqcst`...). The generated mixin is generic over the adaptor (`tpde-encodegen/src/x64/EncCompilerTemplate.hpp`), so the direct compiler includes the same generated headers, built from the same template, with no new template at first.

Most of jaic's instructions are covered by those snippets: `Bin`, `Un`, `Cmp`, `Conv` at every width, `Load` and `Store`, `PtrAdd` (folded into the addressing of a following load or store where it can be), the bit counts and byte swaps, `Sqrt`, `Fabs`, `Fma`, the atomic loads, stores and read-modify-writes, and the 128-bit integer arithmetic of `WideInt`.

Custom code, much of it as in `LLVMCompilerBase` and the two target compilers of `tpde-llvm`:

- **Control flow**: `Jump`, `Branch`, `Switch` and `Ret` with TPDE's own `generate_uncond_branch`, `generate_cond_branch` and `generate_switch`; `Unreachable` and `Trap` as a trap instruction.
- **Calls**: TPDE's `CallBuilder` and `RetBuilder` with the signature plans below; `Callee::Indirect` through a register.
- **Memory**: `Copy` and `Zero` inline up to 64 bytes (as the LLVM path's `INLINE_COPY_MAX`), larger ones as calls to `memcpy` and `memset`; `Memcmp` as a call; `StackAlloc`.
- **Compare-exchange**, `CompareAndSwap` and `AtomicCas` (`cmpxchg`, `ldaxr`/`stlxr` or `cas`), as `tpde-llvm` writes it.
- **Machine instructions**: `CpuId`, `X86Xgetbv`, `X86Timestamp`, `X86Random`, the fences, `X86Pause`, `X86Prefetch`, `Syscall`, `CycleCounter`, `DebugBreak` and `ReturnAddress`, encoded directly with fadec (x86-64) or disarm (AArch64). This removes the limit `-backend tpde` has today: TPDE parses only the inline assembly forms of Clang's `cpuid.h`, while here no assembly text is involved, so the `#asm` string compares (`StringCompare`), `ByteLookup` and `SignMask` can be encoded as well.
- **Wide floats** (`Wide`): `float128` through the compiler runtime (`__addtf3` and kin, in libgcc on both targets), x87 `long double` with fadec's x87 forms, as `tpde-llvm`'s `fp80_*` functions do.
- **`#intrinsic "llvm.*"` foreigns** (`trap`, `debugtrap`, `sqrt`, `floor`, `ceil`, `trunc`, `nearbyint`, `ctpop` and the arm barriers): mapped to the instruction they name, as `jaic-cranelift/src/intrinsics.rs` does, since there is no LLVM to resolve them.
- **No-ops**: `Loc` (a line record, [below](#debug-information)), `BlackBox`, `BlackBoxMemory`; `IsCompileTime` is the constant 0.

A construct it cannot compile is an error naming `tpde-direct` and the construct, before or while compiling, never a fallback to another backend.

## What the LLVM lowering does that the direct path must redo

`crates/jaic-llvm/src/lower/` does more than translate instructions. Each item needs a home in the direct path; most of the deciding is already in shared Rust code, so the direct path gets it as data:

- **Calling conventions.** Both conventions are the C one on both targets: `Conv::Jai` sets no LLVM calling convention, so TPDE's `CCAssignerSysV` and `CCAssignerAAPCS` serve both. By-value C aggregates are classified by `jaic::abi` (`Passing`, `Piece`), which the LLVM and Cranelift backends already share. The Rust side turns each signature into a plan per IR parameter: scalar parts, an aggregate's register pieces (passed as consecutive parts, loaded from the IR's pointer at the call and stored into a slot in the callee's prologue), a byval copy (TPDE's `byval` flag on x86-64; on AArch64 the caller copies and passes the address, as TPDE expects), or an `sret` pointer. AArch64's rule that a multi-piece aggregate takes registers for all its pieces or none is TPDE's `consecutive` count, which is what the LLVM path's `ParamPlan::AggArray` gets from `[2 x i64]` today.
- **`RetPlan::Memory` results.** The same rule as today (`tpde::result_registers`: more results than the C convention returns go through a hidden first pointer to a struct), decided in the shared plan, so `tpde` and `tpde-direct` objects agree.
- **Null checks.** `jaic::ir::NullChecks` already decides which accesses need one, for both native backends; the Rust side records it as a flag on the load, store or copy, and the compiler writes the compare and the branch to a shared helper. The helper (`jaic.null_fail` in the LLVM path) and the read-only globals holding source file names for `CheckFailed` and `BoundsCheck` reports are made by the Rust side as one more IR function and more globals, so the compiler has nothing special for them.
- **Inline assembly.** None: jaic's IR has no assembly text, only the machine-instruction intrinsics above.
- **Module assembly and the fiber routines.** As today: `tpde::assembly` collects `@Module_Asm` and, when the program switches fibers, `jaic::fiber::object_asm`, and LLVM's assembler writes them to `<output>.asm.o`. `FiberInit` and `FiberSwitch` are calls to those global, hidden routines. This keeps a run-time use of LLVM for programs that have either; writing those few routines as bytes would remove it, and is a separate change.
- **Globals and relocations.** `Program::globals` (`init`, `relocs`, `read_only`, `export`, `section`) written through TPDE's assembler: `sym_predef_data`, `sym_def_predef_data` or the zero form, `reloc_sec` for each pointer, in `.data`, `.rodata`, `.data.rel.ro`, `.bss` or the named section, as `tpde-llvm`'s `select_section` does for LLVM globals. Functions with `@Section` go to their own text section the same way.
- **Unwind tables, frame pointers, linkage.** TPDE writes `.eh_frame` and always keeps a frame pointer, as now. `Linkage::Export` names, the LLVM path's internal names and hidden visibility for symbols shared between units come from the same rules.

## Where it lives

- **C++, in `crates/tpde-sys`**: an adaptor, a compiler base over TPDE's `CompilerBase`, and the x86-64 and AArch64 compilers over `CompilerX64` and `CompilerA64` with the generated encoders, built as a static library of their own beside `tpde_llvm`. It reads no LLVM IR and links no LLVM library, but its build still needs LLVM's clang and `tpde-encodegen`, as now. One C entry point compiles one codegen unit to an ELF object in memory, reporting errors as `jaic_tpde_compile` does.
- **Rust, a crate `jaic-tpde`**: it checks the build (the refusals of `tpde::check`, moved somewhere both TPDE paths can use), computes the signature plans and null-check flags, and writes each unit into a flat buffer the C++ side reads: fixed-size instruction records with operands in a side array, blocks in order, value classes, slots, the unit's symbols, globals and relocations. This is the only "lowering" left; it allocates per unit, not per value, and it is the `Lower` stage in `-timings`. jaic's IR itself can't be handed to C++ as it is: it is Rust enums and boxes, with no stable layout.
- **`jaic-cli`**: `-backend tpde-direct` (`CodegenBackend::TpdeDirect`) calls `jaic_tpde::emit_objects` and, when the program has assembly, the assembly writer the `tpde` path uses. A build it cannot write fails.

**Codegen units and threads.** The same `-O0` split as now (`codegen_units`, `partition::flat`; moved where both can use it) and one object per unit, compiled on jaic's thread pool with one TPDE compiler per thread. TPDE's compiler and assembler are not shared between threads, so units are the unit of parallelism, as for LLVM.

**What is shared with Cranelift.** The C ABI classification (`jaic::abi`) and null-check analysis (`jaic::ir::NullChecks`) are shared already. The DWARF writer is shared: it was `jaic-cranelift/src/debuginfo.rs` and is now the `jaic-dwarf` crate ([below](#debug-information)). The instruction lowering itself is not shareable: Cranelift builds Cranelift IR through `FunctionBuilder`, TPDE compiles from the adaptor's view, and what they have in common is jaic's IR, which both read already. The `llvm.*` intrinsic list and the C library helpers Cranelift calls are small enough to share as tables.

## Calling the work done

The prototype is done when `hello`, `matrix`, `nbody` and `gen-10k` build and run on x86-64 Linux, and `bench compile --backends llvm,cranelift,tpde,tpde-direct --flags=-no_debug_info --modes build` compares it with the other three. It replaces `-backend tpde` when the TPDE tests (`cargo nextest run -p jaic-cli --features tpde --test native tpde`: corpus, compiler regressions, C ABI fixtures, fibers, examples) pass with it on both targets.

Scope, roughly: a C++ adaptor of a few hundred lines; a compiler base of the size of the parts of `LLVMCompilerBase.hpp` (6,000 lines) that jaic's smaller instruction set needs, about a third of it; per target a few hundred lines; and a Rust crate of the size of `jaic-cranelift`'s `abi.rs`, `data.rs` and driver. The prototype needs the x86-64 half of the C++ and the scalar, call, memory and check paths; wide floats, atomics, machine instructions and AArch64 follow for parity.

## Debug information

Upstream TPDE writes only `.eh_frame`; its `master` is the vendored commit (`050927e`, 16 November 2026).

The design gives both TPDE paths line tables and function ranges from one writer:

1. **One DWARF writer** (done: `jaic-dwarf`). The `gimli` code that was `jaic-cranelift/src/debuginfo.rs` writes what LLVM's `-O0` debug information describes (compile unit, `DW_TAG_subprogram` with `low_pc` and `high_pc`, lexical blocks, variables, types, `.debug_line`) from a backend-neutral input: per function its symbol, code size, frame size, the code ranges of each source location and the frame offset of each variable. It is a crate of its own, returning sections whose relocations name the caller's symbols. Cranelift keeps writing them into its `object` file (Mach-O patching stays there); TPDE gets them through the C entry point, which adds each section and its relocations to TPDE's ELF assembler (`create_section`, `rename_section`, `reloc_sec`) before the object is built.
2. **Locations, direct path.** The compiler records the text offset each time it reaches an `Inst::Loc`, which is the same record Cranelift gets from its source-location ranges. Slots get frame offsets from TPDE's stack layout, relative to the frame pointer TPDE always keeps, so variables in stack slots cost nothing more there: the writer already describes them.
3. **Locations, LLVM path** (done). The lowering adds line locations only (a compile unit, a `DISubprogram` per function and a `DILocation` per `Loc`, no types or variables) when the writer is TPDE and debug information is on. `tpde-sys/patches/0002-record-code-and-add-sections.patch` makes `tpde-llvm`'s instruction loop record where the code of each new `DebugLoc` starts, and each function's size, and hands them to a callback whose sections it adds to the object. The C entry point passes each location's line and column and each `llvm::Function`; Rust finds the program function by the `FunctionValue` the lowering defined, takes the file from it (LLVM's locations are in the procedure's own file) and calls the same writer (`jaic_tpde::debug::sections`). Variables stay out of scope on this path: they would need TPDE's alloca offsets matched to `#dbg_declare` records. See [TPDE backend](tpde-backend.md).

Tests: `crates/jaic-cli/tests/debug_info.rs` runs a program under gdb (`break file.jai:N`, `run`, `next`, `bt`) and `llvm-dwarfdump --verify` for both paths, `-backend tpde` on x86-64 and arm64 Linux, `-backend tpde-direct` on x86-64.

## Estimate

Measured on one thread without debug information ([where the codegen time goes](tpde-backend.md#where-the-codegen-time-goes), CPU seconds):

| Workload | Today: LLVM IR + TPDE + rest of unit | Direct (estimate): flat buffer + TPDE + rest |
| --- | --- | --- |
| `hello` | 0.011 + 0.005 + 0.001 = 0.017 | about 0.007 |
| `gen-10k` | 0.037 + 0.016 + 0.002 = 0.055 | about 0.02 |
| `gen-60k` | 0.129 + 0.065 + 0.038 = 0.232 | about 0.08 |
| `gen-300k` | 0.599 + 0.302 + 0.210 = 1.111 | about 0.35 |
| `jails` (corpus) | 0.072 + 0.031 + 0.003 = 0.106 | about 0.04 |

How the estimate is made:

- TPDE's own compile is taken as unchanged. jaic's IR has about as many instructions as the LLVM IR made from it (fewer: no separate casts, GEPs or allocas), so this should not be optimistic.
- The flat buffer is one pass writing fixed-size records, with no per-value allocation, hashing or names: about a tenth of building the LLVM module (0.06 s of 0.60 s on `gen-300k`). For comparison, Cranelift builds its own IR, with a `FunctionBuilder` and per-value maps, in 0.37 s there.
- The rest of the unit today is mostly creating and dropping LLVM modules, which goes away; writing the object stays.

So codegen takes about a third of today's CPU time. In wall time, `gen-300k`'s codegen would go from 0.46 s to about 0.15 to 0.2 s, and the build from 1.74 s to about 1.45 to 1.5 s (front end 1.04 s and link unchanged): 15% off the build there, under 10% on `gen-10k`. With debug information on, the default at `-O0`, the gain is larger, because the LLVM path then also builds debug metadata and the direct path writes DWARF from jaic's IR as Cranelift does.

These are estimates from the measured stages: none of it is built, and the prototype's `-timings` replaces them.

## Risks

- **A fourth reading of jaic's IR** (interpreter, LLVM, Cranelift, TPDE): a difference in semantics shows up as a wrong program. The TPDE native tests, the C ABI fixtures and the differential corpus run are the guard, and parity with them is the gate before it replaces `-backend tpde`.
- **TPDE's internal API.** The adaptor concept is documented and stable; `CompilerBase`, `CallBuilder` and the encoders' calling details are not, and `tpde-llvm` moves with them upstream while this compiler would not. A refresh of the vendored copy may need changes here.
- **Two targets.** AArch64 is half of the per-target code and needs an arm64 Linux machine to test.
- **The build still needs LLVM**: its clang for the encoders, and its assembler for module assembly and fibers, unless those are written as bytes later.
- **C ABI by value** is the subtlest part (AArch64 HFAs and the all-or-none rule, x86-64 classification); `jaic::abi` and the C ABI fixtures cover it.

**Cranelift as the fast `-O0` path instead?** No for speed: Cranelift's cost is its compiler, not its IR building (on `gen-300k`, 1.82 s of CPU compiling against TPDE's 0.30 s, after 0.37 s building its IR), and its programs run 1.2 to 1.6 times as long as LLVM's `-O0` ones, where TPDE's run in 0.67 to 0.89 of the time. TPDE writes only ELF for x86-64 and AArch64, so Cranelift stays the `-O0` default on macOS and Windows; on Linux, `tpde-direct` with debug information is the candidate for the default.
