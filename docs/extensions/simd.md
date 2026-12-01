# SIMD

`Extensions/SIMD` provides portable fixed-width vectors. `Vector(T, N)` is `N` lanes of an integer or float type, at most 64 bytes in all. It supports lane-wise arithmetic, comparisons that produce a `Mask`, reductions, shuffles and byte table lookups.

Results are identical on every target (interpreter, x86-64, arm64, wasm). Optimized native builds get vector instructions.

```jai
SIMD :: #import "Extensions/SIMD";
using SIMD;

chunk := load(u8x16, "find the first space", 0);
spaces := eq(chunk, #char " ");                    // Mask(u8, 16)
if any(spaces) print("%\n", first_true(spaces));   // 4
a := splat(f32x4, 1.5) * indices(f32x4);           // 0 1.5 3 4.5
print("%\n", reduce_add(a));                       // 9
```

`#module_parameters(VECTOR_BYTES := 16)` is the width code should prefer. Wasm builds run scalar code unless built with `+simd128`. [Byte_Search](byte-search.md), [Json](json.md) and the [HTTP codec](http-codec.md) use this module.

## Vectors and masks

- `Vector :: struct (T: Type, N: int) { lanes: [N] T; }`. Non-numeric lanes, non-power-of-two counts and vectors over 64 bytes are rejected at compile time.
- `Mask(T, N)` has one all-ones-or-zeros lane per vector lane. This is the layout compare instructions produce on SSE, NEON and wasm.
- Code outside a `#target_features` procedure targets the baseline CPU (SSE2 on x86-64).

## Choosing code by CPU

`cpu_features()` and `best_vector_tier()` detect the CPU. They live in `stdlib/internal/cpu` and are re-exported here.

```jai
f := cpu_features();            // sse42, avx2, avx512, neon, sve
tier := best_vector_tier();     // .BASELINE, .SSE42, .AVX2, .AVX512 or .SVE
```

- On x64, detection uses `cpuid` plus `xgetbv`, so a feature the OS has not enabled reads as absent.
- On arm64, `neon` is always present. `sve` comes from `getauxval` on Linux and Android.
- Other targets report nothing and get the baseline.
- Detection is cached on the first call. `limit_vector_tier(.AVX2)` pretends the CPU has nothing above that tier. Call it before the first dispatched call.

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

The first call fills the table. Later calls are one indirect call. Keep `count_body` `inline` so each version is vectorized for its own features.

During compile-time execution, `pick_target` returns `baseline` without probing a processor. This keeps macros that inspect caller `Code` portable when that code targets another CPU. Runtime detection and dispatch keep their usual behavior, including tier limits. Direct feature queries and assembly keep their target and host restrictions.

Pitfalls:

- `lookup` is not faster in an AVX2 version, because it lowers for the build's features.
- Do not dispatch tiny procedures. Under about 64 bytes, the indirect call costs more than it saves.
- To test a version, call it directly. Only call AVX2 code where `cpu_features().avx2` is true.

## Testing dispatch

Run the module's tests with `jacket test --path stdlib/Extensions/SIMD`. Add `--interp`, or `-os wasm --runner "node --no-warnings tools/wasi_run.ts"`. Interpreted and native results must agree. The dispatch tests are in `tests/cpu-dispatch.jai`.

They cover target-stage dispatch, long byte searches and runtime table resets after compile-time selection. Cross-check them on an ARM64 host:

```sh
jaic -check -os linux -cpu x64 stdlib/Extensions/SIMD/tests/cpu-dispatch.jai
```

A plain `#run` can execute in a separate host build of the code, so it does not exercise that boundary.

## Changing it

- Most operations are plain loops over `lanes` in `inline` procedures that LLVM vectorizes at `-O1` and above. Two use compiler intrinsics ([intrinsics](../language/intrinsics.md)): `lookup` (`byte_lookup`) and `to_bits` of a byte mask (`sign_mask`). `any`, `all` and `none` read the mask as 64-bit words, because a per-lane reduction compiled to a branch per lane.
- New operation: write a loop over `lanes` in an `inline` procedure. Check that `-O2` vectorizes it with `-emit_ir`, or `otool -tV` or `objdump -d`. If LLVM keeps a per-lane loop or branch, reformulate it or add an intrinsic (compiler work).
- Inside `#modify`, `$V: Type` is a variable. Use `type_info`, not `size_of(V)` or `V.T`.
