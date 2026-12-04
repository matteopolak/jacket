# Intrinsics, atomics and assembly

Compiler intrinsics, atomic operations, SIMD and inline `#asm`.

## Intrinsics

Declare a procedure with `#intrinsic` followed by an LLVM intrinsic name in a string literal to bind it to that intrinsic. [@raphael-luba-2023-11-16-jai-compiler-figuring-out-wasm-situation, 2:15:59]

```jai
reverse :: (x: u64) -> u64 #intrinsic "llvm.bitreverse.i64";
```

An intrinsic call is handled by a special compiler hook instead of becoming a procedure call. [@jblow-stream-2019-09-04-compiler-programming-intrinsics-memcpy-memset, 3:04:37]

Intrinsic calls use the same function resolution as other compiler functions and support named arguments. [@jblow-stream-2019-09-04-compiler-programming-intrinsics-memcpy-memset, 3:04:25]

## Inline assembly

The built-in assembler supports x86 only. [@x-2024-12-24-1871638900554317934]

## Atomics

`compare_and_swap` changes a value only if it still equals the supplied old value. [@jblow-2019-04-07-compiler-programming-rant-polymorphic-intrinsics, 0:44:35]

## SIMD

SIMD intrinsics are implemented separately for each backend and for compile-time execution. [@jblow-2020-12-06-q-programming-language-beta-users, 2:52:46]

SIMD intrinsics must be implemented inside the compiler rather than imported from a header by a metaprogram. [@jblow-2020-12-06-q-programming-language-beta-users, 2:52:37]
