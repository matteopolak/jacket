# The `direct` backend

`direct` is jaic's own code generator. It writes unoptimized builds quickly, so that the edit and run cycle does not wait for LLVM. A build it cannot write goes to LLVM as a whole, never procedure by procedure. Optimized builds always use LLVM.

## What `direct` leaves to LLVM

`direct` checks the options, the target and the program before it makes any code. When one of the rules below holds, a build that names `direct` (`-backend direct`, a profile's `backend = "direct"`) fails with `direct does not support ...`. A build that only has it as the default (`-unoptimized_backend direct`, unoptimized WebAssembly) is written whole by LLVM, and the backend line says why. Nothing else sends a build to LLVM: a fault found while code is being made stops the build.

| Rule | When |
| --- | --- |
| `optimization` | the build is optimized (`-o`, `-od`, `-O1` and above) |
| `sanitizers` | `-sanitize` or `-coverage` |
| `emit-ir` | `-emit_ir` |
| `cpu-features` | `-cpu` or target features are set |
| `llvm-output` | `output_llvm_ir` or `output_bitcode` is set |
| `llvm-passes` | `-dev_o0_passes` |
| `frame-pointers` | `enable_frame_pointers = false` |
| `machine-level` | `machine_code_optimization_setting` asks for optimization |
| `target` | the target is not x86-64 or arm64 (Linux, Android, macOS, Windows), or WebAssembly |
| `module-asm` | `jaic-direct` as a library only: `jaic` assembles `@Module_Asm` with LLVM's assembler into an object beside `direct`'s |
| `wide-float` | a `float16`, `float128` or `long double` operation the program has no soft-numbers procedure for |
| `wide-int` | 128-bit division or float conversion with neither `Runtime_Support` nor a runtime library routine (Windows, Android), and any of them in hand-built IR on WebAssembly |
| `llvm-intrinsic` | an `llvm.*` procedure `jaic` does not know |
| `argument-alignment` | a struct aligned above 16 bytes passed to or from C by value as an argument, on x86-64 and arm64 |
| `frame-size` | a procedure whose locals take 1 GiB of stack or more on x86-64, or 15 MiB or more on arm64 |
| `section` | `@Section` on a procedure, on x86-64 and arm64 |
| `wasm-fibers` | fibers on WebAssembly |
| `wasm-cycle-counter` | the cycle counter on WebAssembly |
