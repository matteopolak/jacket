# Intrinsics, atomics and assembly

Compiler intrinsics, atomic operations, SIMD and inline `#asm`.

## Declaring intrinsics

The compiler treats a function or operation as an intrinsic only when the program explicitly declares it as one, and it does not substitute intrinsics for ordinary procedures automatically. [@jblow-2019-07-27-compiler-progress-report-july-2019, 0:17:11] [@jblow-stream-2019-09-04-compiler-programming-intrinsics-memcpy-memset, 0:08:18]

A procedure is declared with `#intrinsic` followed by the name of an LLVM intrinsic in a string literal. [@raphael-luba-2023-11-16-jai-compiler-figuring-out-wasm-situation, 2:15:59]

The next declaration maps `reverse` onto LLVM's bitreverse operation. [@raphael-luba-2023-11-16-jai-compiler-figuring-out-wasm-situation, 3:20:29]

```jai
reverse :: (x: u64) -> u64 #intrinsic "llvm.bitreverse.i64";
```

## Calling intrinsics

A call to an intrinsic is handled by a special compiler hook rather than an ordinary procedure call. [@jblow-stream-2019-09-04-compiler-programming-intrinsics-memcpy-memset, 3:04:37]

Intrinsic calls accept named arguments. [@jblow-stream-2019-09-04-compiler-programming-intrinsics-memcpy-memset, 3:04:33]

The compiler forbids code modifications to intrinsic procedures. [@jblow-2019-04-05-compiler-programming-intrinsics-memcpy-memset, 0:31:43]

## Bit and memory intrinsics

### Bit intrinsics

The bit intrinsics are polymorphic. [@jblow-stream-2021-03-22-crank-session-implementing-bit-intrinsics, 2:27:02]

The bit scan intrinsics accept only integer and pointer types, and the compiler enforces this itself rather than in the function signature. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 0:02:03]

A built-in `memcomp` intrinsic is available. [@jblow-stream-2021-11-13-late-night-compiler-fixprovements, 1:39:08]

Random number intrinsics exist in 16-bit, 32-bit and 64-bit widths, with no 8-bit width. [@jblow-2019-04-07-compiler-programming-rant-polymorphic-intrinsics, 3:36:41]

Values from RDSEED are used to seed the generator behind RDRAND. [@jblow-2019-04-07-compiler-programming-rant-polymorphic-intrinsics, 3:44:31]

### Memory intrinsics

The compiler currently generates the code for `memSet`, which is intended to have no libc dependency. [@jblow-stream-2024-11-06-compiler-q-september-2024, 2:31:03] [@jblow-stream-2024-11-06-compiler-q-september-2024, 2:31:14]

The result of a memcopy may depend on whether it executes at compile time or in a backend. [@jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream, 0:20:05]

Source and destination that overlap may not be copied correctly when compile-time execution or the x64 backend performs the copy. [@jblow-2023-03-14-compiler-q-march-4-2023, 0:10:18]

## Atomic operations

Intrinsics exist for atomics and other CPU-specific instructions. [@jblow-stream-2019-09-04-compiler-progress-report, 0:28:02]

`compare_and_swap` writes its new value only while the stored value matches the supplied old value. [@jblow-2019-04-07-compiler-programming-rant-polymorphic-intrinsics, 0:44:35]

The types accepted by `compare_and_swap` are limited to those eight bytes or smaller. [@jblow-2019-04-07-compiler-programming-rant-polymorphic-intrinsics, 0:43:03]

For x64 release output, the generic path behind `compare_and_swap` calls into the compiler runtime rather than producing one compare-exchange instruction. [@raphael-luba-2023-11-16-jai-compiler-figuring-out-wasm-situation, 4:54:15]

## SIMD

Operators for SIMD data may be defined on a struct's stored data, using assembly instructions. [@the-audio-programmer-2023-06-15-chowdsp-coding-livestream-14-simd-from, 0:02:17]

SIMD intrinsics are built into the compiler, not pulled in en masse from a header through metaprogramming. [@jblow-2020-12-06-q-programming-language-users, 2:52:37]

Certain SIMD intrinsics are meant to resolve to the most efficient form on the target processor, not to one named instruction. [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature-bumxq9akfg, 3:37:52]

Intrinsics that are specific to a platform aim to correspond one-to-one with a machine instruction, though sometimes that instruction does not exist. [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature-bumxq9akfg, 3:37:38]

## Inline assembly

### Blocks

The `#asm` directive introduces a block of assembly code. [@the-audio-programmer-2023-06-15-chowdsp-coding-livestream-14-simd-from, 1:26:14]

Constants can be used inside `#asm` blocks. [@jblow-stream-2021-10-18-value, 2:37:57]

A `#asm` block does not create a new scope, so registers declared in it are visible in the enclosing scope. [@the-audio-programmer-2023-06-15-chowdsp-coding-livestream-14-simd-from, 1:28:10]

Registers declared in one `#asm` block may be spilled to the stack before a later block uses them again. [@the-audio-programmer-2023-06-15-chowdsp-coding-livestream-14-simd-from, 1:28:16]

Each `#asm` block yields the same output on every compile. [@the-audio-programmer-2023-06-15-chowdsp-coding-livestream-14-simd-from, 1:25:57]

Mnemonics in Jai assembly omit the `V` prefix that traditional assemblers use to mark VEX encoding. [@the-audio-programmer-2023-06-15-chowdsp-coding-livestream-14-simd-from, 1:29:33]

### Registers and features

Registers are chosen automatically, and a specific register can be requested where an instruction needs one. [@jblow-stream-2022-05-07-late-night-apollo-time, 1:16:35]

Feature flags can be listed after `#asm` for each block, as shown below. [@jblow-stream-2021-11-21-changing-laws-universe, 3:47:17]

```jai
#asm AVX, AVX2 ()
```

Instruction sizes within a block are chosen automatically from the block's feature set. [@jblow-stream-2021-11-21-changing-laws-universe, 3:47:17]

Within a block whose feature set contains AVX512F, `.z` selects AVX512F. [@jblow-stream-2021-11-21-changing-laws-universe, 3:47:22]

### Operand sizes

An operand's size can be given as an integer after a dot, as in the example below. [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature-bumxq9akfg, 2:55:11]

```jai
popcount.16 result, value
```

Old letter-based operand size suffixes are still accepted, and they are planned to become warnings and later errors. [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature-bumxq9akfg, 2:56:40]

A size can also come from a high-level variable that names a type, or from an integer literal. [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature-bumxq9akfg, 0:57:38]

A question mark in inline assembly precedes a high-level identifier that sizes an operand or an operation. [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature-bumxq9akfg, 0:57:34]

A sizing tag in inline assembly must be a compile-time constant. [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature-bumxq9akfg, 0:57:29]

An inline assembly instruction's size is restricted to 1, 2, 4, or 8. [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature, 4:22:47]

`byte_swap` chooses its x64 instruction by the input's size, and a 1-byte input produces no code. [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature, 0:09:50]

```jai
#if SIZE == 1 {
    // Do nothing.
} else #if SIZE == 2 {
    bswap.w result;
} else #if SIZE == 4 {
    bswap.d result;
} else #if SIZE == 8 {
    bswap.q result;
}
```

## Target support

The compiler's built-in assembler currently supports only x86. [@x-2024-12-24-1871638900554317934]

Assembly blocks do not work when the target is not x64. [@raphael-luba-2023-11-16-jai-compiler-figuring-out-wasm-situation, 1:34:22]
