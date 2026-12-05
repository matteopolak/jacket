# C `long double` (`#jaic_type long_double`, jaic extension)

`#jaic_type long_double` is C's `long double` in the target's format. Programs and `Bindings_Generator` output can use it to call C functions that take or return one.

It is a jaic directive: there is no module to import, and no other name refers to the type. For 128-bit floating point that is the same on every target, use the built-in `float128` ([numbers](../language/types.md)).

```jai
#import "Basic";

Long_Double :: #jaic_type long_double;

libm :: #system_library "libm";
sqrtl :: (x: Long_Double) -> Long_Double #foreign libm;

main :: () {
    one: Long_Double = 1;
    x := one / 3;                // full precision on x86-64 and arm64 Linux
    print("%\n", sqrtl(x));
}
```

## Formats

The format depends on the target:

| Target | C `long double` | `#jaic_type long_double` |
|---|---|---|
| x86-64 Linux, macOS (Intel), MinGW | x87 80-bit, 16 bytes | its own type, `x86_fp80` |
| arm64 Linux, wasm32 | IEEE binary128 | `float128` |
| Apple arm64, Windows x64 MSVC, Windows arm64 | same as `double` | `float64` |

On the last row the type is literally `float64`, and on the middle row it is `float128`, so the rest of this page is about the x87 type.

## Behaviour of the x87 type

- Its `type_info` is a `Type_Info_Float` with `runtime_size` 16, so `Any`, `print`, `type_of` and reflection see a float.
- Operators are `+ - * /`, unary `-`, and `== != < <= > >=` at full precision. Comparisons are IEEE, so NaN is unordered.
- `%`, bit operations and math intrinsics are errors. `Math` procedures take `float64`, so cast first.
- Casts work to and from every integer and float type except `float16`.
- Implicit conversion follows float64's rules. Floats, integers up to 32 bits and untyped literals convert. `s64`, `u64`, `s128`, `u128` and narrowing need a cast.
- `long double + float64` is a `long double`.
- Out-of-range conversion to `s64` matches native builds. x87 gives the minimum, like `fistp`, and binary128 saturates.
- Decimal literals are `float64` first, so `cast(T) 0.1` holds float64's 0.1. `cast(T) 1 / 10` folds at full precision, using the same soft-float as the interpreter.
- `print` shows 21 significant digits in `.SHORTEST` mode, enough to read back the 64-bit significand. The other modes print its exact decimal digits.
- `set_value_from_string` doesn't parse it.
- The interpreter's soft-float matches x87 hardware bit for bit, including round-to-nearest-even, subnormals, infinities and NaN.
- A wide value can be passed to a C variadic: `printf("%Lf", x)`.
- Under `jaic -interp`, C code can't call a Jai `#c_call` procedure taking one, and foreign calls need a host matching the target.
- A `#run` result of the x87 type becomes the target's `long double`. A `float128` result stays `float128`.

## Names and errors

`#jaic_type` takes a name. An unknown one fails with `` unknown jaic extension type `x` ``.

## Target and options

- `-target` and `-os` select the target.
- `Generate_Bindings_Options.use_jaic_long_double` defaults to `true`.
- See also the [C ABI](../native/c-abi.md).

## Changing it

- The IR has no wide scalar register. A value lives in 16 aligned bytes, and each operation is one `Intrinsic::Wide(WideOp, WideFloat)`, emitted by `sema/wide.rs` and lowered in `jaic-llvm`. The interpreter uses `crates/jaic/src/wide_float.rs`.
- Another `#jaic_type` builtin: add a name in `jaic_type` (`sema/expr/idents.rs`).
- Another target's format: `long_double_for` in `sema/mod.rs` plus `abi.rs`. Compare with `clang -target <triple> -S -emit-llvm`.
- A new operation: add a `WideOp`, implement it in `wide_float.rs`, the interpreter, `jaic-llvm` and `stdlib/internal/soft-numbers`, and emit it from `sema/wide.rs`.
