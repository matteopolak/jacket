# Intrinsics, atomics and assembly

Compiler intrinsics, atomic operations, SIMD and inline `#asm`.

## Intrinsics

Declare a procedure with `#intrinsic` followed by an LLVM intrinsic name in a string literal to bind it to that intrinsic. [@community-videos-12, 2:15:59]

```jai
reverse :: (x: u64) -> u64 #intrinsic "llvm.bitreverse.i64";
```

An intrinsic call is handled by a special compiler hook instead of becoming a procedure call. [@stream-archives-93, 3:04:37]

Intrinsic calls use the same function resolution as other compiler functions and support named arguments. [@stream-archives-93, 3:04:25]

## Inline assembly

The built-in assembler supports x86 only. [@x-15]

## Atomics

`compare_and_swap` changes a value only if it still equals the supplied old value. [@jblow-streams-5, 0:44:35]

## SIMD

SIMD intrinsics are implemented separately for each backend and for compile-time execution. [@jblow-talks-4, 2:52:46]

SIMD intrinsics must be implemented inside the compiler rather than imported from a header by a metaprogram. [@jblow-talks-4, 2:52:37]
