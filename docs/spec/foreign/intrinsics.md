# Intrinsics, atomics and assembly

Compiler intrinsics, atomic operations, SIMD and inline `#asm`.

## Intrinsic procedures

### Declaration

A procedure is bound to an LLVM intrinsic by an `#intrinsic` clause that follows its signature and names the intrinsic in a string literal. The following declaration binds a procedure that takes and returns a `u64` to `llvm.bitreverse.i64`.[1]

```jai
reverse :: (x: u64) -> u64 #intrinsic "llvm.bitreverse.i64";
```

### Calls

A procedure becomes an intrinsic only through an `#intrinsic` clause, and the compiler never replaces an ordinary procedure with an intrinsic on its own. It handles a call to an intrinsic separately from an ordinary call, with dedicated bytecode instructions. The code of an intrinsic procedure cannot be edited.[2][3][4][5][6]

### Argument resolution

An intrinsic call is resolved by the same mechanism that resolves other procedure calls, and it can take named arguments. Operations treated as intrinsics take the form of ordinary procedure calls and can be overloaded alongside procedures.[7][8][9]

## Bit intrinsics

The bit procedures in the `Bit_Operations` module are polymorphic.[10]

## Memory intrinsics

The compiler provides `memset`, `memcpy` and `memcmp` as intrinsics, and generates their code itself.[11][12][13]

The code produced for `memset` varies with the backend in use, and `memset` is intended to have no libc dependency.[14][15]

`memcpy` is not defined for overlapping ranges: its result can then differ between compile-time execution and compiled code. At compile time these intrinsics rely on compiler-supplied code, which may forward to the C library.[16][17][18]

## Hardware intrinsics

Intrinsics exist for instructions specific to a CPU, including atomic operations, and the compiler does not use them as automatic replacements for ordinary code.[19]

The random-number instructions come in 16-bit, 32-bit and 64-bit forms, with no 8-bit form. `#asm` does not accept `rdpmc`.[20][21]

## Atomic operations

`compare_and_swap` is a compiler intrinsic. A call to it writes the new value only if the current value still matches the old value that was passed in, and returns whether it did along with the previous value.[22][23]

It works on integers, enums, booleans, floats, pointers and procedures of 1, 2, 4 or 8 bytes.[24]

## Inline assembly

### Blocks

Inline assembly is written in `#asm` blocks.[25][26]

A `#asm` block does not create a new scope, so registers declared inside it are visible in the enclosing scope. Registers declared in one block can be spilled to the stack by the code generator before a later block uses them. For a given block, the compiler produces identical output on every compile.[27][28][29]

### Registers and constants

The compiler selects machine registers, so source code does not have to name them. Naming a particular register is possible for an instruction that needs one. Constants can be used in `#asm` blocks.[30][31]

### Operand sizes

Inside `#asm`, a `?` after a mnemonic sets the size of the operation from a value outside the block, as in `popcnt?T`. What follows the `?` may name a type, or it may be an integer literal. Its value must be known at compile time.[32][33][34]

A dot followed by an integer gives an operand its size. The older letter-based suffixes are deprecated but still accepted. The following instruction applies the `.16` size to `popcnt`.[35][36][37]

```jai fragment
#asm { popcnt.16 result, value; }
```

### Feature sets

An `#asm` block can be given feature flags after the directive, and the compiler sizes its instructions based on that feature set. The `.z` size names a 512-bit operand and needs AVX512F in the block's feature set. The following directive gives a block the AVX and AVX2 feature flags.[38][39]

```jai fragment
#asm AVX, AVX2 { }
```

### Mnemonics and targets

Mnemonics written in Jai have no V prefix, which conventional assemblers attach to instructions encoded with VEX. The compiler includes a built-in assembler, and that assembler currently supports only x86. An `#asm` block does not work when the target is not x64.[40][41][42]

### Shifts

Shift operations can be expressed with `shrd` in an `#asm` block. The following block implements a shift with a `shrd` instruction.[43]

```jai fragment
#asm {
    mov high:, [p + 8];
    shrd [p + 0], high, x;
}
```

## SIMD

Operators on vector data that a struct holds can be written as procedures that use `#asm`.[44]

## Extensions

[Intrinsics and assembly extensions](../extensions/intrinsics-extensions.md): arm64 `#asm` blocks, and how a block runs.

[1]: @raphael-luba-2023-11-16-jai-compiler-figuring-out-wasm-situation 2:15:59
[2]: @jblow-stream-2019-09-04-compiler-programming-intrinsics-memcpy-memset 0:08:18
[3]: @jblow-2019-04-05-compiler-programming-intrinsics-memcpy-memset 0:30:50
[4]: @jblow-stream-2019-09-04-compiler-programming-intrinsics-memcpy-memset 3:04:37
[5]: @jblow-2019-04-05-compiler-programming-intrinsics-memcpy-memset 0:43:43
[6]: @jblow-2019-04-05-compiler-programming-intrinsics-memcpy-memset 0:31:43
[7]: @jblow-stream-2019-09-04-compiler-programming-intrinsics-memcpy-memset 3:04:25
[8]: @jblow-stream-2019-09-04-compiler-programming-intrinsics-memcpy-memset 3:04:33
[9]: @jblow-stream-2019-09-04-compiler-programming-intrinsics-memcpy-memset 0:10:41
[10]: @jblow-stream-2021-03-22-crank-session-implementing-bit-intrinsics 2:27:02
[11]: @jblow-stream-2019-09-04-compiler-programming-intrinsics-memcpy-memset 3:04:10
[12]: @jblow-stream-2021-11-13-late-night-compiler-fixprovements 1:39:08
[13]: @jblow-stream-2024-11-06-compiler-q-september-2024 2:31:03
[14]: @jblow-stream-2020-07-23-compiler-pro-gramming-pipeline-cleanup-stuff 1:13:06
[15]: @jblow-stream-2024-11-06-compiler-q-september-2024 2:31:14
[16]: @jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream 0:20:05
[17]: @jblow-2023-03-14-compiler-q-march-4-2023 0:10:18
[18]: @jblow-stream-2019-09-04-compiler-programming-intrinsics-memcpy-memset 0:12:35
[19]: @jblow-stream-2019-09-04-compiler-progress-report 0:28:02
[20]: @jblow-2019-04-07-compiler-programming-rant-polymorphic-intrinsics 3:36:41
[21]: @jblow-2019-04-07-compiler-programming-implementing-16-intrinsics 2:29:44
[22]: @jblow-stream-2019-09-04-super-jetlagged-compiler-programming-intrinsic 0:32:46
[23]: @jblow-2019-04-07-compiler-programming-rant-polymorphic-intrinsics 0:44:35
[24]: @jblow-2019-04-07-compiler-programming-rant-polymorphic-intrinsics 0:43:03
[25]: @raphael-luba-2026-06-17-jai-compiler-bug-smashing-party 2:46:11
[26]: @the-audio-programmer-2023-06-15-chowdsp-coding-livestream-14-simd-from 1:26:14
[27]: @the-audio-programmer-2023-06-15-chowdsp-coding-livestream-14-simd-from 1:28:10
[28]: @the-audio-programmer-2023-06-15-chowdsp-coding-livestream-14-simd-from 1:28:16
[29]: @the-audio-programmer-2023-06-15-chowdsp-coding-livestream-14-simd-from 1:25:57
[30]: @jblow-stream-2022-05-07-late-night-apollo-time 1:16:35
[31]: @jblow-stream-value 2:37:57
[32]: @jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature-bumxq9akfg 0:57:34
[33]: @jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature-bumxq9akfg 0:57:38
[34]: @jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature-bumxq9akfg 0:57:29
[35]: @jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature-bumxq9akfg 2:55:11
[36]: @jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature 4:22:47
[37]: @jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature-bumxq9akfg 2:56:40
[38]: @jblow-stream-2021-11-21-changing-laws-universe 3:47:17
[39]: @jblow-stream-2021-11-21-changing-laws-universe 3:47:22
[40]: @the-audio-programmer-2023-06-15-chowdsp-coding-livestream-14-simd-from 1:29:33
[41]: @x-2024-12-24-1871638900554317934
[42]: @raphael-luba-2023-11-16-jai-compiler-figuring-out-wasm-situation 1:34:22
[43]: @jblow-stream-2022-05-07-late-night-apollo-time 2:32:30
[44]: @the-audio-programmer-2023-06-15-chowdsp-coding-livestream-14-simd-from 0:02:17
