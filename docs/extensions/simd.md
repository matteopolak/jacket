# SIMD

`Extensions/SIMD` has portable fixed-width vectors: `Vector(T, N)` is `N` lanes of an integer or float type in at most 64 bytes, with lane-wise arithmetic, comparisons, reductions, shuffles and byte table lookups. Use it for a vectorized loop that has to run on every target and give the same result there, including in the interpreter and in wasm. Optimized native builds use vector instructions.

```jai
#import "Basic";
SIMD :: #import "Extensions/SIMD";
using SIMD;

main :: () {
    chunk := load(u8x16, "find the first space", 0);
    spaces := eq(chunk, #char " ");                    // Mask(u8, 16)
    if any(spaces) print("%\n", first_true(spaces));
    a := splat(f32x4, 1.5) * indices(f32x4);
    print("% %\n", a.lanes, reduce_add(a));
}
```

```text
4
[0, 1.5, 3, 4.5] 9
```

`v[i]` is lane `i`, also through a pointer: for `p: *u32x4`, `p[1]` is lane 1 of `p.*` and `(p + 1).*` is the next vector. A comparison gives a `Mask(T, N)`, one lane of all ones or zeros per vector lane.

A lane that isn't a number, a count that isn't a power of two and a vector over 64 bytes are compile errors. The preferred width is the `VECTOR_BYTES` module parameter (16 by default). Code outside a `#target_features` procedure is built for the baseline CPU, SSE2 on x86-64. Wasm builds run scalar code unless built with `+simd128`, which only the LLVM backend accepts for a whole build; either backend uses `simd128` inside a `#target_features "simd128"` procedure. One difference in results: big-endian 64-bit PowerPC treats `float32` lanes smaller than about 1.2e-38 as zero.

## Choosing code by CPU

`cpu_features()` says what the processor has: `sse42`, `avx2`, `avx512`, `neon`, `sve`, `sha`, `sha2`, `sha512`, `aes` and `carryless_multiply`. `best_vector_tier()` sums it up as `.BASELINE`, `.SSE42`, `.AVX2`, `.AVX512` or `.SVE`. Detection happens once, and a feature the OS hasn't enabled reads as absent. 32-bit x86 and targets other than x86-64 and arm64 report nothing. To try the slower paths, call `limit_vector_tier(.AVX2)` before anything is dispatched.

Calling a `#target_features` procedure on a CPU without the feature is undefined behaviour, so let `pick_target` choose among versions:

```jai fragment
count_base :: (data: *u8, n: s64) -> s64 { return count_body(u8x16, data, n); }
count_avx2 :: (data: *u8, n: s64) -> s64 #target_features "avx2" { return count_body(u8x32, data, n); }

count_table: type_of(count_base) = count_first;
count_first :: (data: *u8, n: s64) -> s64 {
    count_table = pick_target(count_base, avx2 = count_avx2);
    return count_table(data, n);
}
count :: (data: *u8, n: s64) -> s64 { return count_table(data, n); }
```

The first call fills the table and later ones cost one indirect call, which isn't worth paying for inputs under about 64 bytes. Keep `count_body` `inline`, so that each version is vectorized for its own features. At compile time `pick_target` returns the baseline. On x86-64 the direct backend's baseline does `lookup` a byte at a time, so give a lookup-heavy loop an `avx2` version. To test one version, call it directly, and an AVX2 one only where `cpu_features().avx2`.

## SHA instructions

The arm64 SHA-1, SHA-256 and SHA-512 instructions and the x86-64 SHA-NI ones are procedures on `u32x4` and `u64x2`. In a program built for its processor family each one is that instruction, so the processor must have it. Compile-time execution and programs for other processors compute the same result.

| Instructions | Procedures | Target feature | Ask with |
| --- | --- | --- | --- |
| x86-64 SHA-NI | `sha1rnds4`, `sha1nexte`, `sha1msg1`, `sha1msg2`, `sha256rnds2`, `sha256msg1`, `sha256msg2` | `sha` | `can_call_x86_sha()`, `cpu_features().sha` |
| arm64 SHA-1 and SHA-256 | `sha1c`, `sha1p`, `sha1m`, `sha1h`, `sha1su0`, `sha1su1`, `sha256h`, `sha256h2`, `sha256su0`, `sha256su1` | `sha2` | `can_call_arm_sha2()`, `cpu_features().sha2` |
| arm64 SHA-512 | `sha512h`, `sha512h2`, `sha512su0`, `sha512su1` | `sha3` | `can_call_arm_sha512()`, `cpu_features().sha512` |

Call them only where the processor has the feature, as for any `#target_features` procedure; `can_call_*` is true there and wherever the portable code runs. Operands are in the order of Intel's intrinsics for x86 and the Arm C language extensions for arm64, lane 0 the low bits.

```jai fragment
// Four SHA-256 rounds with Arm's instructions, else the same rounds in portable code.
rounds :: (abcd: u32x4, efgh: u32x4, wk: u32x4) -> u32x4, u32x4 #target_features "sha2" {
    return sha256h(abcd, efgh, wk), sha256h2(efgh, abcd, wk);
}

abcd, efgh = rounds(abcd, efgh, wk);   // only where can_call_arm_sha2()
```

## Carry-less multiply and AES round

`carryless_multiply(a, b)` multiplies two `u64` values with xor in place of addition, and `aes_decrypt_round(state, key)` is one round of AES decryption on a `u8x16`. CRC folding, GCM and Meow hash are built on them. On x86-64 each runs `pclmulqdq` or `aesdec` where the processor has it, and computes the same result with ordinary operations elsewhere and at compile time, so you can call them without a check. The portable AES round reads a table, so its time depends on the data: don't decrypt secrets with it.

```jai
#import "Basic";
SIMD :: #import "Extensions/SIMD";

main :: () {
    product := SIMD.carryless_multiply(0b11, 0b11);
    zero: SIMD.u8x16;
    round := SIMD.aes_decrypt_round(zero, zero);
    print("% %\n", product[0], round[0]);
}
```

```text
5 82
```

Use these procedures, and the vectors above, when the code has to run on any target. Write `#asm` or `#asm ARM64` when you need an instruction the module has no name for: a block is for one CPU, and you check `cpu_features()` and provide the other path yourself.
