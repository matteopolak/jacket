# Fiber stack switching

`fiber_init` / `fiber_switch` (see [interpreter](interpreter.md)) swap stacks with two small assembly routines, `jaic_fiber_switch` and `jaic_fiber_prepare`, one file per CPU and calling convention in `crates/jaic/src/fiber/`. They work on a four-word `Context`, which is also the layout of `Fiber_Context` in the standard library.

## The shared assembly

The same assembly text is used twice:

- inside `jaic`, assembled with `global_asm!` for the interpreter's native stacks (`fiber::host`);
- inside every compiled program, pasted into the LLVM module as module-level asm (`fiber::module_asm`), for every target the backend supports, including ones `jaic` itself isn't built for.

Compiled programs contain no Rust, so a coroutine crate can't supply the switch routine. The caller also owns the stack and the context (which carries Windows stack bounds), which crates don't allow.

powerpc64 is big-endian ELFv1, where a function's address is that of a descriptor in `.opd`. `powerpc64-elfv1.s` defines the code under the dotted names and a descriptor under each plain name. The first switch to a new fiber calls its entry through the descriptor `jaic_fiber_prepare` was given, so `entry` must be a Jai procedure's address. `lld` refuses ELFv1, so link powerpc64 programs with GNU `ld` (`docs/maintainers/tools/linux-container.md`).

## Adding a target

A new target needs a `.s` file and a case in `module_asm` and `host`. Keep the `Context` offsets (0, 8, 16, 24) in sync with the assembly. Tests: `fiber::tests`, `crates/jaic-llvm/tests/fiber_asm.rs`. Interpreter fiber stack sizes are constants in `interp/fibers.rs`.
