# Cranelift backend

`crates/jaic-cranelift` is the code generator for unoptimized native builds. It writes the objects with [Cranelift](https://cranelift.dev); linking is the same as for the [LLVM backend](llvm-backend.md). Optimized builds, and any build Cranelift cannot write, are written by LLVM. `-backend llvm` makes LLVM write unoptimized builds too.

What to expect:

- **Debug information without unwind tables.** Cranelift builds carry DWARF line tables, procedures, lexical scopes, variables, globals and types, as LLVM's `-O0` builds do ([debug info](debug-info.md)). There are no unwind tables; frame pointers are kept, so debuggers and stack traces walk the stack through them.
- **Slower programs.** Generated code takes 1.0 to 1.7 times the cycles of LLVM's `-O0` output.
- **Single-pass register allocation.** Cranelift's fastest allocator, which is why code generation is fast and the code is slower.

## How it works

`emit_objects` in `lib.rs`:

1. Checks the build options and the target (`check_options`, `isa::target_isa`). Anything it cannot build is an `Error::Unsupported`, here or later while lowering; nothing is written.
2. Declares every function, foreign symbol, global and helper in one `ObjectModule` (`data::Symbols::declare`).
3. Compiles the functions on jaic's thread pool (`jaic::pool::units`), largest first, in tasks of about 2,000 IR instructions. Each task lowers IR into a Cranelift `Function` (`function.rs`, `inst.rs`, `intrinsics.rs`, `checks.rs`) and compiles it to machine code with relocations.
4. Defines the compiled bytes in the module in order, then globals and their relocations.
5. With debug information, writes the DWARF sections into the same object (`debuginfo.rs`) and then the object file.

The IR maps directly: an IR value is defined once and blocks are in reverse post-order, so IR values become Cranelift values with no variables or phis. Aggregates stay in memory. A slot aligned to more than 16 bytes, the frame alignment Cranelift gives, is a larger slot with its address rounded up.

**C ABI** (`abi.rs`). Aggregate classification is `jaic::abi`'s, shared with LLVM. Cranelift passes scalars only, so a by-value aggregate becomes its register pieces, `StructArgument` (x86-64 stack copies) or a pointer. On AArch64 the all-or-nothing register rule and Apple's stack-only variadic arguments are done by passing padding arguments that use up the registers. Jai-convention procedures use the platform's C convention.

**x86-64 variadic calls.** System V wants `%al` to hold an upper bound on the vector registers a variadic call uses, and Cranelift cannot set it. Such a call goes through `jaic.variadic_call` (`mov eax, 8; jmp r15`) with the callee in Cranelift's pinned register, `r15`, which the caller saves and restores around the call.

**Checks.** Null checks use `jaic::ir::NullChecks`, the same elision as LLVM. A failed check calls `Runtime_Support`'s reporter and traps; a null check calls the local `jaic.null_fail`, which takes the location packed in one argument.

**Debug information** (`debuginfo.rs`). Each `Inst::Loc` becomes an `ir::SourceLoc` that indexes the function's table of (file, line, column, scope). After compilation, Cranelift's source-location ranges give the line table and the code of each lexical scope. A named variable at a slot's address is that stack slot, found at its frame-pointer offset (`MachBufferFrameLayout`); any other address (an aggregate parameter's pointer, an over-aligned slot) is copied to a pointer slot of its own when it is defined and described with `DW_OP_deref`. Types follow `jaic-llvm`'s mapping. `gimli` writes DWARF 4 with relocations against sections. Mach-O debug sections stay in the objects, where lldb and `dsymutil` read each address as its value in place, so offsets between debug sections are written directly and addresses get the target section's address once the object is laid out (`patch_macho`).

**Unwinding.** Linux objects get a `.eh_frame` section (`unwind.rs`) from Cranelift's unwind information, with function addresses relative to each entry so position-independent links need no text relocations; glibc's `backtrace` needs it, since it does not follow frame pointers. macOS objects have none: its `backtrace` follows frame pointers. The few functions written as bytes (`Helper::machine_code`) have no entry.

**Byte lookup.** On x86-64 `ByteLookup` loads and tests one byte at a time: Cranelift's `swizzle` needs `pshufb` (SSSE3), which baseline x86-64 lacks, and otherwise calls a library routine nothing defines.

**Helpers.** Instructions Cranelift has no operation for (`rdtsc`, `cntvct_el0`, `pause`, `yield`, `cpuid`, `xgetbv`) are small functions written as bytes (`data::Helper::machine_code`). Fibers use the same stack-switch and stack-prepare routines as LLVM builds, copied as bytes from `jaic::fiber::code`; a test in `jaic::fiber` checks the copies against the assembled routines. `cpuid` and `xgetbv` take an output pointer (`jaic.cpuid(leaf, subleaf, out)`, `jaic.xgetbv(index, out)`) because they return several values and `cpuid` overwrites `rbx`; the call site reads the results back from a stack slot. `sin`, `cos` and `round` call libc.

## Speed

On the generated 100,000-line benchmark (`bench compare --modes build --sizes 100000`, Apple M5, 10 cores), Cranelift's codegen phase takes 0.54 to 0.56 of LLVM's `-O0` time (0.08 s against 0.15 s) and the whole build 0.82 to 0.88, with or without LLVM's debug info. With Cranelift's default allocator, codegen was no faster than LLVM's. Executables are 3 to 14% larger. Generated programs take 1.04 to 1.73 times LLVM's `-O0` cycles on `benchmarks/runtime/`.

## What it does not do

- optimized builds (`-o`, `-od`, `-O1` and above), sanitizers, coverage, LLVM IR or bitcode output, `-cpu` features
- targets other than x86-64 and arm64 on Linux and macOS
- `#asm` instructions with no portable lowering (`StringCompare`, `syscall`, x86 timestamp and random instructions), `long double`, runtime-sized stack allocations, `@Section` on procedures
- Microsoft C++ member results

Each of these is an `Error::Unsupported`. Options and the intrinsics lowering never compiles (`check_options`, `check_program`) are found before any function is compiled, so LLVM takes the build without the wasted Cranelift work; other constructs are found when their function is lowered. The driver (`generate::with` in `crates/jaic-cli/src/backend.rs`) then has LLVM write the build and says so on the `Backend` line:

```text
   Compiling hello (hello.jai)
     Backend llvm 23.1.6, since Cranelift does not support optimized builds (`-o`, `-od`, `-O1` and above)
    Finished optimized in 0.38s
```

With `-backend`, the line always shows; without it, only under `-verbose`. A Cranelift build shows `Backend cranelift 0.134.4`.

### How often LLVM takes over

Measured on macOS arm64 by building every program with `-backend cranelift` and counting `Backend` lines:

| Programs | Builds | Written by LLVM | Why |
| --- | --- | --- | --- |
| `tools/differential/jaic_sweep.py --backend cranelift corpus regressions upstream examples` | 741 | 2 | `StringCompare` (the two `asm-string-compare` regressions) |
| `jacket test -- -backend cranelift` in `stdlib/` | 2,880 | 1 | a runtime-sized stack allocation (`Autorun`'s `run_native` golden test) |

Before fibers were supported they were the third corpus fallback (`http`). Both backends pass and fail the same corpus cases and stdlib tests.

`-codegen_units` does not apply: there is one object. `#target_features` procedures are compiled for the baseline, since this backend emits no vector instructions that the features would allow.

## How to change it

- A new IR instruction or intrinsic: add it to `inst.rs` or `intrinsics.rs`. If it cannot be lowered, return `self.unsupported(...)`.
- A new option LLVM honours: honour it, or return `unsupported(...)` from `check_options` so LLVM builds it. Never ignore an option that changes behaviour.
- `Error::Failed` is for faults (I/O, a Cranelift error); it stops the build instead of handing it to LLVM.
- Debug info: positions come from `Cx::set_loc`, variable homes from `Cx::place_vars`, and `debuginfo.rs` writes the DWARF. A new type kind goes in `Writer::ty`, as in `jaic-llvm`'s `DebugInfo::ty`. Test with `cargo nextest run -p jaic-cli --test debug_info cranelift`.
- Test with `cargo nextest run -p jaic-cli --test native cranelift`. Those tests run the corpus, the compiler regressions, the C ABI fixtures (x86-64 too, under Rosetta) and the examples with Cranelift.

## Configuration

- `-backend llvm|cranelift` (`jaic-cli-args`). Without it, unoptimized builds use Cranelift and optimized builds LLVM (`generate::with` in `crates/jaic-cli/src/backend.rs`), decided from the build's final options, so a metaprogram's `optimization_level` counts.
- The `cranelift` feature of `jaic-cli` (on by default) builds it in. Without it, `-backend cranelift` builds with LLVM and says why.
- `MACOSX_DEPLOYMENT_TARGET` sets the macOS version recorded in objects, as for LLVM (`jaic_native::macos_deployment_target`).

## Dependencies

- `cranelift-codegen`, `cranelift-frontend`, `cranelift-module`, `cranelift-object` (Apache-2.0 WITH LLVM-exception), pinned to one version; `gimli` and `object`, the versions Cranelift uses.
- `jaic` (IR, ABI classification, null-check elision, thread pool) and `jaic-native` (options, link).
