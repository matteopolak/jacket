# Cranelift backend

`crates/jaic-cranelift` is the code generator for unoptimized native builds. It writes the objects with [Cranelift](https://cranelift.dev); linking is the same as for the [LLVM backend](llvm-backend.md). Optimized builds, and any build Cranelift cannot write, are written by LLVM. `-backend llvm` makes LLVM write unoptimized builds too.

What to expect:

- **Debug information.** Cranelift builds carry line tables, procedures, lexical scopes, variables, globals and types, as LLVM's `-O0` builds do ([debug info](../../targets/debug-info.md)): DWARF on Linux and macOS, CodeView on Windows. Frame pointers are kept, so debuggers and stack traces can walk the stack through them; Linux and Windows objects also have unwind tables.
- **Slower programs.** Generated code takes 1.0 to 1.7 times the cycles of LLVM's `-O0` output.
- **Single-pass register allocation.** Cranelift's fastest allocator, which is why code generation is fast and the code is slower.

## How objects are written

`emit_objects` in `lib.rs`:

1. Checks the build options and the target (`check_options`, `isa::target_isa`). Anything it cannot build is an `Error::Unsupported`, found here or by the scans in step 2 (`check_program`, `check_lowering`); nothing is written and the program is whole.
2. Declares every function, foreign symbol, global and helper in one `ObjectModule` (`data::Symbols::declare`), then finds what lowering would refuse: `Symbols::check_data` for pointers in globals and `check_lowering` for call signatures and operations that depend on their operands. Lowering asserts instead of refusing.
3. Compiles the functions on jaic's thread pool (`jaic::pool::units`), largest first, in tasks of about 2,000 IR instructions. Each task lowers IR into a Cranelift `Function` (`function.rs`, `inst.rs`, `intrinsics.rs`, `checks.rs`) and compiles it to machine code with relocations.
4. Defines the globals and their relocations, constants last, then each function's compiled bytes as its task finishes, in task order (`jaic::pool::units_in_order`). Each function leaves the program with `Program::take_funcs` and is freed (`Func::release_body`) when compiled.
5. With debug information, writes the DWARF sections (`debuginfo.rs`, with `jaic-dwarf` describing them), or on Windows the CodeView sections (`codeview.rs`), into the same object, then the unwind tables (`unwind.rs`) and the object file. Each global's bytes and relocations are freed as the global is defined, the globals themselves (`Program::release_globals`) before the first function is compiled. A build that fails with `Error::Unsupported` leaves the program whole for LLVM (the scans run first, so a rejected global or call does not wait for the code), and one that succeeds cannot be written again from the same program.

The IR maps directly: an IR value is defined once and blocks are in reverse post-order, so IR values become Cranelift values with no variables or phis. Aggregates stay in memory. A slot aligned to more than 16 bytes, the frame alignment Cranelift gives, is a larger slot with its address rounded up.

**C ABI** (`abi.rs`). A signature is planned once by `jaic::abi::SigPlan`, shared with LLVM and TPDE (result in registers or through a hidden pointer, the dropped out-pointer, each aggregate's classification and register budget); this file maps the plan onto Cranelift types, and each distinct signature a call needs is lowered once and reused. Cranelift passes scalars only, so a by-value aggregate becomes its register pieces, `StructArgument` (x86-64 stack copies) or a pointer. On AArch64 the all-or-nothing register rule and Apple's stack-only variadic arguments are done by passing padding arguments that use up the registers. Jai-convention procedures use the platform's C convention. On Windows that is `WindowsFastcall`, by the Microsoft x64 rules: an aggregate of 1, 2, 4 or 8 bytes goes in one integer register, any other is passed by pointer to a copy and returned through a hidden pointer, and a variadic `float` or `float64` is passed as its bits in the integer register, which is where the callee reads it.

**x86-64 variadic calls.** System V wants `%al` to hold an upper bound on the vector registers a variadic call uses, and Cranelift cannot set it. Such a call goes through `jaic.variadic_call` (`mov eax, 8; jmp r15`) with the callee in Cranelift's pinned register, `r15`, which the caller saves and restores around the call.

**Checks.** Null checks use `jaic::ir::NullChecks`, the same elision as LLVM. A failed check calls `Runtime_Support`'s reporter and traps; a null check calls the local `jaic.null_fail`, which takes the location packed in one argument.

**Debug information** (`debuginfo.rs`, `codeview.rs`). Each `Inst::Loc` becomes an `ir::SourceLoc` that indexes the function's table of (file, line, column, scope). After compilation, Cranelift's source-location ranges give the line table and the code of each lexical scope. A named variable at a slot's address is that stack slot, found at its frame-pointer offset (`MachBufferFrameLayout`); any other address (an aggregate parameter's pointer, an over-aligned slot) is copied to a pointer slot of its own when it is defined and described with `DW_OP_deref`. The description is `jaic-dwarf`'s, shared with `-backend tpde`; Cranelift installs its sections. Types follow `jaic-llvm`'s mapping. `gimli` writes DWARF 4 with relocations against sections. Up to eight runs of functions (one per 500 functions, split by how much each has to write, so the object depends on the program alone) are separate compile units, built and encoded in parallel, and the last also holds the globals (a unit with no code would leave lldb without breakpoint locations); `Encoded::concat` joins their sections and moves each reference by where its unit starts. A unit repeats the types its variables use. Mach-O debug sections stay in the objects, where lldb and `dsymutil` read each address as its value in place, so offsets between debug sections are written directly and addresses get the target section's address once the object is laid out: the object is written to the file, and `patch_macho` then reads, patches and writes back each debug section in it.

**CodeView** (`codeview.rs`). Windows objects get `.debug$S` and `.debug$T` from the same lines, scopes and variable homes, in the records LLVM's `-O0` output uses: `S_GPROC32_ID` with `S_FRAMEPROC`, `S_LOCAL` with frame-pointer-relative ranges (or `S_DEFRANGE_REGISTER_REL_INDIR` for a variable reached through a pointer), `S_BLOCK32` for lexical scopes, line tables with columns, and `S_UDT` for each named type. Type names come from `jaic_native::codeview_names`, so the natvis file matches both backends' builds. Structs are referred to through forward declarations, completed once their field lists are written. A scope is written as one block only when its code is a single range once gaps holding no positioned code are joined; otherwise its variables belong to the enclosing scope. Every address is a `SECREL` and `SECTION` relocation pair.

**Windows objects** (`isa.rs`, `data.rs`). `x86_64-pc-windows-msvc` objects are COFF. They are built with `is_pic` off and every reference colocated, so calls and data addresses are RIP-relative; with `is_pic` on, every symbol address would load from a GOT, which COFF has not and the `object` crate emulates with `.refptr` stubs. Frames larger than a page are probed inline (`enable_probestack`), since Windows grows the stack one guard page at a time. Only foreign symbols that code or a global refers to are declared (`Program::referenced_foreigns`): the program can list foreign procedures nothing compiled calls, with libraries that are not linked, and the Microsoft linkers fail on any undefined symbol no input defines, even an unreferenced one. Data a DLL exports is read through its `__imp_` pointer, and `#program_export` procedures are listed in a `.drectve` section as `/EXPORT:` directives, as LLVM writes them. MinGW and arm64 Windows are not supported.

**Constants** (`data.rs`, `function.rs`). Read-only globals nothing names share one data object, `jaic.constants`. A function names a global by its number (external-name namespace 2), not by that object, and `Symbols::place_global` turns the relocation into one against the object with the global's offset added to its addend when the function is put in the module. The function's bytes therefore do not depend on the other constants, which a stored function needs. Position independent code reaches every symbol through the GOT, which cannot carry an offset, so a function that takes no imported symbol's address is compiled for a second target without it (`isa::near_isa`): its calls and symbols are direct, and it calls `memcpy`, `memmove` and `memset` itself (`Cx::call_mem`), since the frontend's calls to them would be text relocations. The few functions that take an imported address keep the offset in their code. A function that passes or receives an aggregate on the stack is compiled for the position independent target as well, since the code generator copies that aggregate with a call to `memcpy` it names as far away.

**Unwinding** (`unwind.rs`). Linux objects get a `.eh_frame` section from Cranelift's unwind information, with function addresses relative to each entry so position-independent links need no text relocations; glibc's `backtrace` needs it, since it does not follow frame pointers. Windows objects get `.xdata` (each function's `UNWIND_INFO`) and `.pdata` (one `RUNTIME_FUNCTION` per function, with image-relative `ADDR32NB` relocations); the crash runtime's `StackWalk64` and `RtlVirtualUnwind` need them, and every x64 function that calls or allocates stack must have one. macOS objects have none: its `backtrace` follows frame pointers. The few functions written as bytes (`Helper::machine_code`) have no entry.

**128-bit integers** (`wide_int.rs`). `s128` and `u128` values stay in memory and are loaded as Cranelift's `i128`. Addition, subtraction, multiplication, bitwise operations, shifts, comparisons, conversions to and from 64-bit integers and the overflow checks of addition and subtraction are native instructions; a shift by 128 or more gives 0 (or the sign for a signed right shift). Division, remainder and the conversions to and from `float32` and `float64` call the runtime library's `__divti3`, `__udivti3`, `__modti3`, `__umodti3`, `__floattidf`, `__floatuntidf`, `__floattisf`, `__floatuntisf`, `__fixdfti` and `__fixunsdfti`, which Linux and macOS links provide (macOS from `libclang_rt.osx.a`); the lowering handles `MIN / -1`, values out of range and `NaN` itself. The overflow check of a product is built from 64-bit multiplications. On Windows the toolchain has no such routines and `Runtime_Support` does these operations, so they never reach the backend; a program built without `Runtime_Support` goes to LLVM.

**Byte lookup.** On x86-64 `ByteLookup` loads and tests one byte at a time: Cranelift's `swizzle` needs `pshufb` (SSSE3), which baseline x86-64 lacks, and otherwise calls a library routine nothing defines.

**Wide floats.** `float16`, `float128` and `long double` are not Cranelift's own. The x87 routines (`long_double_*`) widen each operand to the binary128 that holds it exactly and round once to 64 bits; their results match the processor's, NaN choice and default NaN included (`tests/compiler/native/c-long-double/soft-x87.jai`). Unnormals, pseudo-NaNs and pseudo-infinities, which the processor rejects as operands, give the default NaN, and a pseudo-denormal is read as the smallest normal's range. `soft-x87-table.jai` checks the routines against hardware results for these encodings (`crates/jaic/tests/fixtures/x87-edges.txt`). The compiler instantiates the `stdlib/internal/soft-numbers` procedures for the operations a program uses once the backend is known (`Compiler::prepare_compiled_output_for`, with `CAPABILITIES`), and `jaic::ir::legalize_func` replaces each operation with the call as the function is lowered. This holds with `-backend cranelift` and without `-backend`; a build Cranelift still cannot write (`jaic::ir::first_gap`) goes to LLVM, which ignores the procedures.

**Helpers.** Instructions Cranelift has no operation for are small functions written as bytes (`data::Helper::machine_code`): `rdtsc`, `rdtscp`, `pause`, `lfence`, `sfence`, `mfence`, the four `prefetch` hints, `rdrand` and `rdseed` of 16, 32 and 64 bits, `syscall`, `cpuid` and `xgetbv` on x86-64, the x86 SHA instructions (`Helper::Sha`, called only from procedures with the `sha` target feature, which `#asm SHA` adds), and `cntvct_el0`, `yield` and the arm64 SHA instructions (`Helper::ArmSha`, for procedures with `sha2` or `sha3`) on arm64. The x86-64 helpers have Microsoft x64 variants where the calling convention changes the bytes. Each fence and each prefetch hint is its own instruction, since Cranelift has only one fence and no prefetch. Fibers use the same stack-switch and stack-prepare routines as LLVM builds, copied as bytes from `jaic::fiber::code`; a test in `jaic::fiber` checks the copies against the assembled routines. `cpuid`, `xgetbv`, `rdtscp`, `rdrand` and `rdseed` take an output pointer (`jaic.cpuid(leaf, subleaf, out)`, `jaic.rdrand32(out)`) because they return several values (or a success flag) and `cpuid` overwrites `rbx`; the call site reads the results back from a stack slot. `syscall` takes a pointer to the seven words (number and six arguments) it loads into the kernel's registers, and returns the raw result. `sin`, `cos` and `round` call libc.

## Speed

Cranelift's codegen phase does less work than LLVM's `-O0` and the whole build is shorter, with or without LLVM's debug info. With Cranelift's default allocator, codegen was no faster than LLVM's. Executables are 3 to 14% larger.

This page quotes no seconds, since they follow the machine and its load. Compare the work: build the same program with each backend under valgrind's cachegrind on one thread (`-threads 1`) and compare the instructions, and compare the `jaic-alloc:` counts of `-timings_raw`; `tools/bench/gate.py` does this for its native workloads ([performance gate](../tools/perf-gate.md)), and its allocation counts see only Rust code, which is where Cranelift runs ([note](../tools/perf-gate.md#cranelift-and-the-allocation-counts)). A generated program's speed is its cycles, or instructions retired, under `perf stat` on `benchmarks/runtime/`, against the same program built with LLVM's `-O0`.

## What it does not do

- optimized builds (`-o`, `-od`, `-O1` and above), sanitizers, coverage, LLVM IR or bitcode output, `-cpu` features
- targets other than x86-64 and arm64 on Linux and macOS, and x86-64 Windows (MSVC)
- `#asm` SIMD string compares (`StringCompare`), the x86 machine instructions on targets other than x86-64, `@Section` on procedures
- Microsoft C++ member results
- the address of a DLL's variable in a global's initializer

Each of these is an `Error::Unsupported`. Options, the constructs `jaic_cranelift::CAPABILITIES` leaves out (`jaic::ir::first_gap`: `float16`, `float128` and `long double` arithmetic, the 128-bit routines a Windows toolchain lacks; and by value, as `jaic::abi::SigPlan::gap` finds them, the `#asm` SSE4.2 string compares (`pcmpistri` and its kin), a C `long double` (or a struct holding only one) passed or returned by value on x86-64, as in a call to `sqrtl`, whose result is in `st(0)` and whose argument is 16-byte aligned on the stack, and a struct of binary128 `long double`s on AArch64, which Cranelift has no vector register for) and `llvm.*` operations `jaic::ir::LlvmIntrinsic` does not name (`check_options`, `check_program`) are found before any function is compiled, so LLVM takes the build without the wasted Cranelift work; the call signatures and operations that depend on their operands are found by `check_lowering`, before any function is compiled. The driver (`generate::with` in `crates/jaic-cli/src/backend.rs`) then has LLVM write the build and says so on the `Backend` line:

```text
  codegen              llvm 23.1.6 (fallback: Cranelift does not support optimized builds (`-o`, `-od`, `-O1` and above))
```

The backend is on the `codegen` row, which shows with the other status rows (a terminal, or `JAIC_PROGRESS`), and under `-verbose` as a `backend` row in any output. A Cranelift build shows `cranelift 0.134.4`.

### How often LLVM takes over

Measured on macOS arm64 by building every program with `-backend cranelift` and counting the backend on the `codegen` row:

| Programs | Builds | Written by LLVM | Why |
| --- | --- | --- | --- |
| `tools/differential/jaic_sweep.py --backend cranelift corpus regressions upstream examples` | 741 | 2 | `StringCompare` (the two `asm-string-compare` regressions) |

Before fibers were supported they were the third corpus fallback (`http`). A `..` spread next to other arguments for one variadic parameter is an error in programs and in modules, and what follows it lowers into code nothing reaches, so no backend sees it. Both backends pass and fail the same corpus cases and stdlib tests.

`-codegen_units` does not apply: there is one object. `#target_features` procedures are compiled for the baseline, since this backend emits no vector instructions that the features would allow.

## Changing the backend

- A new IR instruction or intrinsic: add it to `inst.rs` or `intrinsics.rs`. If it cannot be lowered, return `self.unsupported(...)`.
- A new option LLVM honours: honour it, or return `unsupported(...)` from `check_options` so LLVM builds it. Never ignore an option that changes behaviour.
- `Error::Failed` is for faults (I/O, a Cranelift error); it stops the build instead of handing it to LLVM.
- Debug info: positions come from `Cx::set_loc`, variable homes from `Cx::place_vars`, and `jaic-dwarf` describes the DWARF that `debuginfo.rs` installs. A new type kind goes in `jaic-dwarf`'s `Writer::ty`, as in `jaic-llvm`'s `DebugInfo::ty`. Test with `cargo nextest run -p jaic-cli --test debug_info cranelift`. CodeView: a new type kind goes in `codeview.rs`'s `Writer::ty` too, and `cargo nextest run -p jaic-cranelift --test codeview` reads the records back with `llvm-readobj` and `llvm-pdbutil`; on Windows, `--test visualizers cdb_natvis` checks them in a debugger.
- Test with `cargo nextest run -p jaic-cli --test native cranelift`. Those tests run the corpus, the compiler regressions, the C ABI fixtures (x86-64 too, under Rosetta) and the examples with Cranelift.

## Choosing the backend

- `-backend llvm|cranelift|tpde` (`jaic-cli-args`). `tpde` is never chosen without the flag ([TPDE backend](tpde-backend.md)). Without it, unoptimized builds use Cranelift and optimized builds LLVM (`generate::with` in `crates/jaic-cli/src/backend.rs`), decided from the build's final options, so a metaprogram's `optimization_level` counts.
- The `cranelift` feature of `jaic-cli` (on by default) builds it in. Without it, `-backend cranelift` builds with LLVM and says why.
- `MACOSX_DEPLOYMENT_TARGET` sets the macOS version recorded in objects, as for LLVM (`jaic_native::macos_deployment_target`).

## Crates it uses

- `cranelift-codegen`, `cranelift-frontend`, `cranelift-module`, `cranelift-object` (Apache-2.0 WITH LLVM-exception), pinned to one version; `gimli` and `object`, the versions Cranelift uses.
- `jaic` (IR, ABI classification, null-check elision, thread pool) and `jaic-native` (options, link).
