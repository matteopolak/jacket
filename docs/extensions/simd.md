# SIMD

`Extensions/SIMD` provides portable fixed-width vectors: `Vector(T, N)` is `N` lanes of an integer or float type in at most 64 bytes, with lane-wise arithmetic, comparisons that give a `Mask`, reductions, shuffles and byte table lookups. Results are identical in the interpreter and on x86-64, arm64 and wasm; big-endian 64-bit PowerPC treats `float32` lanes below the smallest normal number (about 1.2e-38) as zero; optimized native builds use vector instructions and the interpreter runs each comparison, arithmetic, bitwise and mask operation as one step on the whole vector. [Text](text.md), [Json](json.md) and the [HTTP codec](http-codec.md) use it.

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

`v[i]` is lane `i`, also through a pointer: for `p: *u32x4`, `p[1]` is lane 1 of `p.*` and `(p + 1).*` is the next vector.

A non-numeric lane, a count that isn't a power of two or a vector over 64 bytes is rejected at compile time. A `Mask(T, N)` has a lane of all ones or zeros per vector lane, the layout SSE, NEON and wasm compares produce. `#module_parameters(VECTOR_BYTES := 16)` is the preferred width, wasm builds run scalar code unless built with `+simd128` (the direct backend refuses that, and uses `simd128` in a `#target_features "simd128"` procedure), and code outside a `#target_features` procedure targets the baseline CPU (SSE2 on x86-64).

## Choosing code by CPU

`cpu_features()` reports `sse42`, `avx2`, `avx512`, `neon`, `sve`, `sha`, `sha2`, `sha512`, `aes` and `carryless_multiply`, and `best_vector_tier()` returns `.BASELINE`, `.SSE42`, `.AVX2`, `.AVX512` or `.SVE`. x86-64 detection uses `cpuid` and `xgetbv`, so a feature the OS hasn't enabled reads as absent; 32-bit x86 reports nothing, as `#asm` is x86-64 only; arm64 always has `neon` and gets `sve` from `getauxval` on Linux and Android; other targets report nothing. Detection is cached on the first call, and `limit_vector_tier(.AVX2)` hides every tier above, if called before the first dispatched call. A `#target_features` procedure is undefined on a CPU without the feature, so `pick_target` chooses among versions:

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

The first call fills the table and later ones are one indirect call; keep `count_body` `inline` so each version is vectorized for its own features. At compile time `pick_target` returns the baseline without probing a processor, so macros that inspect the caller's `Code` stay portable when it targets another CPU. `lookup`, being `inline`, uses the features of the procedure it is written in, so in an LLVM build a version gets its own instructions, the direct backend uses AVX2 in an `avx2` version and its baseline reads a `lookup` one byte at a time on x86-64 (arm64 builds use NEON everywhere); under about 64 bytes the indirect call costs more than it saves; and to test a version, call it directly, AVX2 code only where `cpu_features().avx2`.

## SHA instructions

The arm64 SHA-1, SHA-256 and SHA-512 instructions and the x86-64 SHA-NI ones are procedures on `u32x4` and `u64x2`. In a program for its processor each is the instruction, in an `#asm` block, so the processor must have it. Compile-time execution and programs for other processors compute the same result.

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

`tests/sha.jai` computes SHA-1, SHA-256 and SHA-512 digests with each set and compares every procedure on random operands with the portable code, and `jaic-cli/tests/native/sha_procedures.rs` checks that the executables hold the instructions; both skip a CPU without the feature, the SHA-NI digests running on GitHub's x86-64 runners.

## Carry-less multiply and AES round

`carryless_multiply(a, b)` multiplies two `u64` values with xor in place of addition, and `aes_decrypt_round(state, key)` is one round of AES decryption on a `u8x16`. CRC folding, GCM and Meow hash are built on them. On x86-64 each runs `pclmulqdq` or `aesdec` where the processor has it, and computes the same result with ordinary operations elsewhere and at compile time, so you can call them without a check. The ordinary AES round reads a table, so its time depends on the data: don't decrypt secrets with it.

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

## Testing dispatch

Run `jacket test --path stdlib/Extensions/SIMD`, also with `--interp` and with `-os wasm --runner "node --no-warnings tools/wasi_run.ts"`; interpreted and native results must agree. `tests/cpu-dispatch.jai` covers target-stage dispatch, long byte searches and resetting runtime tables after compile-time selection, and can be cross-checked on an arm64 host (a plain `#run` can execute in a separate host build and doesn't cross that boundary):

```sh
jaic -check -os linux -cpu x64 stdlib/Extensions/SIMD/tests/cpu-dispatch.jai
```
