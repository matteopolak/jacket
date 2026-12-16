# SIMD

`Extensions/SIMD` provides portable fixed-width vectors. `Vector(T, N)` is `N` lanes of an integer or float type, at most 64 bytes in all. It supports lane-wise arithmetic, comparisons that produce a `Mask`, reductions, shuffles and byte table lookups.

Results are identical on every target (interpreter, x86-64, arm64, wasm). Optimized native builds use vector instructions.

```jai
SIMD :: #import "Extensions/SIMD";
using SIMD;

chunk := load(u8x16, "find the first space", 0);
spaces := eq(chunk, #char " ");                    // Mask(u8, 16)
if any(spaces) print("%\n", first_true(spaces));   // 4
a := splat(f32x4, 1.5) * indices(f32x4);           // 0 1.5 3 4.5
print("%\n", reduce_add(a));                       // 9
```

`#module_parameters(VECTOR_BYTES := 16)` is the preferred width. Wasm builds run scalar code unless built with `+simd128`. [Byte_Search](byte-search.md), [Json](json.md) and the [HTTP codec](http-codec.md) use this module.

## Vectors and masks

- `Vector :: struct (T: Type, N: int) { lanes: [N] T; }`. Non-numeric lanes, non-power-of-two counts and vectors over 64 bytes are rejected at compile time.
- `Mask(T, N)` has one all-ones-or-zeros lane per vector lane, the layout compare instructions produce on SSE, NEON and wasm.
- Code outside a `#target_features` procedure targets the baseline CPU (SSE2 on x86-64).

## Choosing code by CPU

`cpu_features()` and `best_vector_tier()` detect the CPU.

```jai
f := cpu_features();            // sse42, avx2, avx512, neon, sve, sha, sha2, sha512
tier := best_vector_tier();     // .BASELINE, .SSE42, .AVX2, .AVX512 or .SVE
```

- On x64, detection uses `cpuid` plus `xgetbv`, so a feature the OS has not enabled reads as absent.
- On arm64, `neon` is always present. `sve` comes from `getauxval` on Linux and Android.
- Other targets report nothing and get the baseline.
- Detection is cached on the first call. `limit_vector_tier(.AVX2)` hides every tier above it; call it before the first dispatched call.

A `#target_features "avx2"` procedure is undefined on a CPU without the feature. `pick_target` chooses among versions:

```jai
count_base :: (data: *u8, n: s64) -> s64 { return count_body(u8x16, data, n); }
count_avx2 :: (data: *u8, n: s64) -> s64 #target_features "avx2" { return count_body(u8x32, data, n); }

count_table: type_of(count_base) = count_first;
count_first :: (data: *u8, n: s64) -> s64 {
    count_table = pick_target(count_base, avx2 = count_avx2);
    return count_table(data, n);
}
count :: (data: *u8, n: s64) -> s64 { return count_table(data, n); }
```

The first call fills the table; later calls are one indirect call. Keep `count_body` `inline` so each version is vectorized for its own features.

During compile-time execution, `pick_target` returns `baseline` without probing a processor, so macros that inspect caller `Code` stay portable when that code targets another CPU. Runtime detection and dispatch, including tier limits, are unchanged. Direct feature queries and assembly keep their target and host restrictions.

Pitfalls:

- `lookup` is not faster in an AVX2 version, because it lowers for the build's features.
- Do not dispatch tiny procedures: under about 64 bytes the indirect call costs more than it saves.
- To test a version, call it directly, and call AVX2 code only where `cpu_features().avx2` is true.

## SHA instructions

`sha256h`, `sha1c`, `sha512h` and the rest of the arm64 SHA-1, SHA-256 and SHA-512 instructions, and `sha256rnds2`, `sha1rnds4` and the rest of the x86-64 SHA-NI instructions, are procedures on `u32x4` and `u64x2`. Each compiles to its instruction in a build for a CPU that has it, and in a procedure declared `#target_features` for it. Anywhere else, including the interpreter and other architectures, it computes the same result with ordinary operations.

| Instructions | Procedures | Target feature | Ask with |
| --- | --- | --- | --- |
| x86-64 SHA-NI | `sha1rnds4`, `sha1nexte`, `sha1msg1`, `sha1msg2`, `sha256rnds2`, `sha256msg1`, `sha256msg2` | `sha` | `can_call_x86_sha()`, `cpu_features().sha` |
| arm64 SHA-1 and SHA-256 | `sha1c`, `sha1p`, `sha1m`, `sha1h`, `sha1su0`, `sha1su1`, `sha256h`, `sha256h2`, `sha256su0`, `sha256su1` | `sha2` | `can_call_arm_sha2()`, `cpu_features().sha2` |
| arm64 SHA-512 | `sha512h`, `sha512h2`, `sha512su0`, `sha512su1` | `sha3` | `can_call_arm_sha512()`, `cpu_features().sha512` |

The procedures are compiled for their feature, so call them only where the processor has it, as for any `#target_features` procedure. `can_call_*` is true wherever the portable code runs (compile-time execution, the other architecture) and where the processor has the feature. Operands are in the order of Intel's intrinsics for x86 and of the Arm C language extensions for arm64, with lane 0 the low bits.

```jai,ignore
// Four SHA-256 rounds with Arm's instructions, else the same rounds in portable code.
rounds :: (abcd: u32x4, efgh: u32x4, wk: u32x4) -> u32x4, u32x4 #target_features "sha2" {
    return sha256h(abcd, efgh, wk), sha256h2(efgh, abcd, wk);
}

abcd, efgh = rounds(abcd, efgh, wk);   // only where can_call_arm_sha2()
```

`tests/sha.jai` computes SHA-1, SHA-256 and SHA-512 digests with each set and compares every procedure's results on random operands with the portable code's, so a build that runs the instructions is checked against them. `jaic-cli/tests/native/sha_procedures.rs` checks that the executables of both backends hold the instructions. Both are skipped on a CPU that lacks the feature: the SHA-NI digests run on GitHub's x86-64 runners.

## Testing dispatch

Run the module's tests with `jacket test --path stdlib/Extensions/SIMD`, also with `--interp` and with `-os wasm --runner "node --no-warnings tools/wasi_run.ts"`. Interpreted and native results must agree. `tests/cpu-dispatch.jai` covers target-stage dispatch, long byte searches and runtime table resets after compile-time selection. Cross-check it on an ARM64 host:

```sh
jaic -check -os linux -cpu x64 stdlib/Extensions/SIMD/tests/cpu-dispatch.jai
```

A plain `#run` can execute in a separate host build of the code and does not exercise that boundary.

## Changing it

- Most operations are plain loops over `lanes` in `inline` procedures that LLVM vectorizes at `-O1` and above. Two use compiler intrinsics ([intrinsics](../language/intrinsics.md)): `lookup` (`byte_lookup`) and `to_bits` of a byte mask (`sign_mask`). `any`, `all` and `none` read the mask as 64-bit words, because a per-lane reduction compiled to a branch per lane.
- New operation: write a loop over `lanes` in an `inline` procedure. Check that `-O2` vectorizes it, with `-emit_ir`, `otool -tV` or `objdump -d`. If LLVM keeps a per-lane loop or branch, reformulate it or add an intrinsic (compiler work).
- Inside `#modify`, `$V: Type` is a variable. Use `type_info`, not `size_of(V)` or `V.T`.
