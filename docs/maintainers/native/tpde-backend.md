# TPDE backend

`-backend tpde` has [TPDE](https://github.com/tpde2/tpde) compile jaic's IR to machine code in one pass, with no LLVM module in between. It writes unoptimized x86-64 Linux builds when asked for by name. A build it cannot write fails; it is never handed to LLVM or Cranelift.

```sh
jaic main.jai -backend tpde
```

What to expect:

- **Fast code generation.** On `gen-60k` the codegen stage takes 30 ms against 75 ms for Cranelift and 217 ms for LLVM ([speed](#speed)). Its programs run a little faster than LLVM's `-O0` ones.
- **Line tables, no variables.** With debug information on (the `-O0` default), the build has line tables and one `DW_TAG_subprogram` per procedure, so gdb and lldb break by `file:line`, step and show backtraces. Variables, lexical blocks and types are not described.
- **x86-64 Linux, unoptimized only.** Other targets and optimized builds use Cranelift or LLVM ([Cranelift backend](cranelift-backend.md), [LLVM backend](llvm-backend.md)), and without `-backend tpde` so do unoptimized x86-64 Linux ones.

## Getting it

**Release builds for Linux x86-64 include TPDE**: the archive, the Homebrew formula and `install.sh` on Linux. A jaic built for any other target has no TPDE compiler, and `-backend tpde` fails with a message saying so.

From source, build `jaic-cli` with `--features tpde`. On x86-64 Linux it builds TPDE's C++ with `crates/tpde-sys`:

- The build needs `cmake`, Python 3 and the `clang` and `clang++` of the LLVM install the build finds through `LLVM_SYS_<major><minor>_PREFIX` (or `llvm-config` on `PATH`). TPDE's instruction encoders are generated from a C template compiled to LLVM bitcode, and that clang must read and write the same LLVM version as the install's libraries. Nothing of LLVM is linked into TPDE, and a release `jaic` that opens its LLVM backend as a library (`lazy-llvm`) still starts without loading LLVM.
- On other targets the feature builds nothing.
- Without the feature, `-backend tpde` fails with `this jaic was built without TPDE`.
- Release archives get it from `build_pgo.py --tpde` ([releases](../tools/releases.md#how-a-release-is-built)).

`tpde-sys/vendor/` holds the parts of TPDE and its submodules (fadec, disarm, spdlog) that the build uses, at the commits in `vendor/SOURCE.txt`, and `tools/native/vendor_tpde.py` refreshes it and applies `tpde-sys/patches/`. Of TPDE's LLVM front end only the C template for the encoders is kept.

## How objects are written

- **`crates/tpde-sys`** holds the C++ side: an adaptor over a flat form of one codegen unit (`src/jai/jai_tpde.h`), the x86-64 compiler over TPDE's `CompilerX64` (`src/jai/JaiCompilerX64.cpp`) with the encoders `tpde-encodegen` derives from the template, and the Rust view of the flat module (`src/jai.rs`). It reads no LLVM IR. One C entry point compiles a unit to an ELF object in memory, and TPDE's log messages become the error text.
- **`crates/jaic-tpde`** checks the build, names the symbols, and lowers each function of an `ir::Program` to the flat module: the semantics of jaic's IR (implicit width changes, division and shift rules, null and bounds checks, memory results, intrinsics as calls) are spelled out there, so the C++ side maps each instruction to one TPDE encoder or a short sequence. `Lower`, `Emit` and `Unit` in `-timings_raw` are its stages.
- **Codegen units.** The program's functions are shared among units, the largest first to the unit with the least work, one unit per 10,000 IR instructions and at most two per thread (`-codegen_units` sets the number, `-no_split` makes one). Each unit lowers, compiles and writes its own object on jaic's thread pool with its own TPDE compiler; unit 0 also defines the data. A unit's object declares only the symbols it refers to, and only the internal functions and globals another unit uses become global and hidden (`crates/jaic-tpde/src/units.rs`).
- **Calls** use the C convention on x86-64 System V for both Jai and C procedures. By-value C aggregates and `long double`s are classified by `jaic::abi` and passed as register pieces, TPDE's `byval` copies or a hidden result pointer, with `st(0)` for an x87 result (`lower/c_abi.rs`). A procedure with more than two integer or two floating-point results returns the rest through a hidden first pointer.
- **Wide numbers.** TPDE declares what it lowers itself (`jaic_tpde::CAPABILITIES`): no 128-bit instructions, no `float16` or `float128`. `jaic::ir::legalize_func` rewrites each function's `s128` and `u128` operations that 64-bit halves express (addition, subtraction, the bitwise operations, negation, comparisons, the overflow checks of addition and subtraction, conversions to and from 64-bit integers) as the function is lowered (the program is never copied whole), and the system runtime's `__multi3` family does the rest (`lower/wide_int.rs`). x87 `long double` arithmetic, comparisons and the `float32`, `float64` and `s64` conversions are machine-code helpers, and the other conversions call the runtime's 128-bit routines (`lower/x87.rs`). `float128` and `float16` operations are calls into `Runtime_Support`'s own routines (`stdlib/internal/soft-numbers`): the compiler instantiates the ones the program needs once the backend is known (`prepare_compiled_output_for`), and `legalize_func` replaces each operation with the call.
- **Machine instructions.** `cpuid`, `xgetbv`, `rdtscp`, the fences, `prefetch`, `rdrand`, `rdseed`, `syscall`, `#asm` byte lookups and fibers are encoded as bytes through helper routines (`jaic_native::machine_code`, shared with Cranelift, and `lower/machine.rs`).
- **Debug information.** Line tables and one `DW_TAG_subprogram` per procedure (name, `low_pc`, `high_pc`) are written by `jaic-dwarf` from where TPDE placed each function and each `Inst::Loc` (`crates/jaic-tpde/src/debug.rs`) and added to TPDE's object. TPDE does not report the frame offsets of the IR's slots yet, so variables are not described.

## What it does not do

A build that needs any of these fails, naming the construct and the procedure, before an object is written:

- targets other than x86-64 Linux, and a jaic not built for x86-64 Linux
- optimized builds (`-o`, `-od`, `-O1` and above), sanitizers, coverage, `-cpu` and target features, `machine_code_optimization_setting`, `-dev_o0_passes`, and writing LLVM IR or bitcode (`-emit_ir`, `output_llvm_ir`, `output_bitcode`): there is none
- module assembly (`@Module_Asm`) and placing a procedure or global in a section (`@Section`)
- runtime-sized stack allocations, which a variadic call that mixes spread arrays and values makes
- the `#asm` string compares (`pcmpistri` and its kin), which Cranelift lacks too
- variables, lexical blocks and types in debug information

The constructs are found as the program is compiled, and then the build fails:

```text
error[cli-failure]: tpde does not support this target: it writes ELF objects for x86-64 Linux only (target aarch64-apple-darwin)
```

A construct TPDE cannot compile is reported with TPDE's own message after `TPDE could not compile this build:`.

## Speed

The codegen stage of a TPDE build runs far fewer instructions than LLVM's or Cranelift's, and the front end, the same for all three, is most of every build. TPDE's programs and executables are about the size and speed of LLVM's `-O0` ones.

This page quotes no seconds, since they follow the machine and its load. To see the stage breakdown, build the same generated program (`tools/benchgen.py`, 10,000 and 60,000 lines) with each backend on one thread (`-threads 1`) under valgrind's cachegrind, and read the instructions and the `jaic-alloc:` counts per stage that `-timings_raw` prints ([performance gate](../tools/perf-gate.md)). A program's speed is its cycles under `perf stat`.

## Changing the backend

- A new IR instruction or intrinsic: lower it in `crates/jaic-tpde/src/lower/` to the flat instructions, and add a compiler case in `src/jai/JaiCompilerX64.cpp` only when no existing one fits. When there is no form for it, return `unsupported(...)` naming it.
- A new option that changes code generation: refuse it in `check` (`crates/jaic-tpde/src/lib.rs`) with the option's name.
- Test on Linux x86-64 with `cargo nextest run -p jaic-cli --test native tpde` (the corpus, the compiler regressions, the C ABI fixtures, the fibers and the examples with TPDE; `tpde_refuses_what_it_cannot_build` runs on every host) and `cargo nextest run -p jaic-cli --test debug_info tpde` (line tables with `llvm-dwarfdump --verify` and gdb). CI's `tpde` job runs them on Linux x64 when `crates/tpde-sys`, `jaic-tpde`, `jaic-dwarf`, `jaic-native` or `jaic-cli` change ([job selection](../tools/ci-job-selection.md)).

## Crates it uses

- TPDE (Apache-2.0 WITH LLVM-exception), with fadec (BSD-3-Clause), disarm (BSD-3-Clause) and spdlog (MIT), vendored in `crates/tpde-sys`.
- `jaic-dwarf` for debug information, and `jaic-native` for options and the machine-code routines it shares with Cranelift.
