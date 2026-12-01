# `Long_Double` (jaic extension)

`Long_Double` is C's `long double` in the target's format. Programs and `Bindings_Generator` output can use it to call C functions that take or return one {#ext.2}.

It is visible only after `#import "Extensions/Long_Double";` {#ext.1}, so code that doesn't opt in stays portable. The module is `stdlib/Extensions/Long_Double/module.jai`. See [extensions](../extensions/README.md).

```jai
#import "Basic";
#import "Extensions/Long_Double";

libm :: #system_library "libm";
sqrtl :: (x: Long_Double) -> Long_Double #foreign libm;

main :: () {
    one: Long_Double = 1;
    x := one / 3;                                    // full precision on x86-64 / arm64 Linux
    print("% %\n", sqrtl(x), LONG_DOUBLE_IS_WIDE);  // printed through float64
}
```

## Formats

The format depends on the target {#ext.4}:

| Target | C `long double` | `Long_Double` |
|---|---|---|
| x86-64 Linux, macOS (Intel), MinGW | x87 80-bit, 16 bytes | wide, `x86_fp80` |
| arm64 Linux, wasm32 | IEEE binary128 | wide, `fp128` |
| Apple arm64, Windows x64 MSVC, Windows arm64 | same as `double` | `float64` itself |

`LONG_DOUBLE_IS_WIDE` is `Long_Double != float64`. On the last row `Long_Double` is literally `float64` {#ext.5}, so the rest of this page does not apply there.

## Behaviour of the wide type

- Its `type_info` is a `Type_Info_Float` with `runtime_size` 16, so `Any`, `print`, `type_of` and reflection see a float {#ext.6}.
- Operators are `+ - * /`, unary `-`, and `== != < <= > >=` at full precision. Comparisons are IEEE, so NaN is unordered {#ext.7}.
- `%`, bit operations and math intrinsics are errors. `Math` procedures take `float64`, so cast first {#ext.8}.
- Casts work to and from every integer and float type.
- Implicit conversion follows float64's rules. Floats, integers up to 32 bits and untyped literals convert. `s64`, `u64` and narrowing need a cast {#ext.9}.
- `Long_Double + float64` is a `Long_Double` {#ext.10}.
- Out-of-range conversion to `s64` matches native builds. x87 gives the minimum, like `fistp`, and binary128 saturates {#ext.11}.
- Decimal literals are `float64` first, so `cast(Long_Double) 0.1` holds float64's 0.1. `cast(Long_Double) 1 / 10` folds at full precision {#ext.12}, using the same soft-float as the interpreter {#ext.13}.
- `print` converts to `float64`. It shows at most float64's digits, and out-of-range values as `Inf` or `0` {#ext.14}. Read the bytes for exact output.
- `set_value_from_string` doesn't parse it {#ext.15}.
- The interpreter's soft-float matches x87 hardware bit for bit, including round-to-nearest-even, subnormals, infinities and NaN {#ext.16}.
- A wide value can be passed to a C variadic: `printf("%Lf", x)` {#ext.17}.
- Under `jaic -interp`, C code can't call a Jai `#c_call` procedure taking one, and foreign calls need a host matching the target.

## Names and errors

The module names the builtin with `Long_Double :: #jaic_type long_double;`. An unknown name fails with `` unknown jaic extension type `x` `` {#ext.3}. Without the import, `Long_Double` is just an unknown identifier.

## Target and options

- `-target` and `-os` select the target.
- `Generate_Bindings_Options.use_jaic_long_double` defaults to `true`.
- See also the [C ABI](../native/c-abi.md).

## Changing it

- The IR has no wide scalar register. A value lives in 16 aligned bytes, and each operation is one `Intrinsic::Wide(WideOp, WideFloat)`, emitted by `sema/wide.rs` and lowered in `jaic-llvm`. The interpreter uses `crates/jaic/src/wide_float.rs`.
- Another compiler-backed extension type follows the same pattern as `#jaic_type`: add a name in `jaic_type` (`sema/expr.rs`) and export it from `stdlib/Extensions/<Name>/module.jai`.
- Another target's format: `long_double_for` in `sema/mod.rs` plus `abi.rs`. Compare with `clang -target <triple> -S -emit-llvm`.
- A new operation: add a `WideOp`, implement it in `wide_float.rs`, the interpreter and `jaic-llvm`, and emit it from `sema/wide.rs`.
