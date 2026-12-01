# Integers, floats, literals and overflow checks

The scalar types are `s8`..`s64`, `u8`..`u64`, `float32` (also `float`), `float64` and `bool`. `int` is `s64` {#num.1}. jaic adds `s128`, `u128` and `float128` ([128-bit numbers](#128-bit-numbers)), and `float16` ([half-precision floats](#half-precision-floats)).

Literals are untyped until a declaration, argument or operator types them. An untyped integer defaults to `s64` {#num.2}.

```jai
a := 5;                    // s64
b := 2.25193;              // float64
c: float = 0.12345678;     // float32
u: u8 = 200;
w: u16 = u;                // widening is implicit
x: u8 = some_u16;          // error: type mismatch
y: u8 = 300;               // error: constant 300 does not fit in u8
z: s8 = 0xff;              // -1: hex, binary and ~ constants may fill the bits
```

## Literals

- An untyped decimal float takes its type from context. It is `float64` when nothing types it, whatever its digits {#num.3}.
- `f: float32 = 0.1`, a `float32` field or parameter, and `x * 2.5` with `x: float32` keep the literal `float32` without a cast.
- Between `float32` and `float64` overloads, an untyped literal, float or integer, prefers `float64` {#num.4}. A call whose result context expects a float type gives that type to its literal arguments instead: `x: float32 = log(2)` and `log(x) / log(2)` with `x: float32` call `log(float32)`, and `y: float32 = max(0.5, 1.5)` makes `$T` `float32`.
- A float magnitude beyond `float32` can't be stored implicitly. `x: float32 = 1.0e39;` is an error, while `cast(float32) 1.0e39` is infinity {#num.18}.
- An integer literal must fit 128 bits {#num.19}. Past `s64` and `u64` it needs a 128-bit type. `18446744073709551615` is a valid `u64` {#num.9}, and `-9223372036854775808` is a valid `s64` {#num.10}.
- `1_000`, `0xFF_FF` and `0b1010` work {#num.11}.
- `0h` bit-pattern literals take exactly 4, 8 or 16 hex digits. 4 or 8 digits select `float32`, and 16 select `float64`.

## Conversion and arithmetic

- Implicit conversion only goes to a type holding the whole source range {#num.5}. Narrowing {#num.6} and constants that don't fit {#num.7} are errors.
- A negative constant never fits an unsigned type: `x: u32 = -1;`. A decimal constant must fit the signed range: `x: s16 = 40000;`.
- A hex, binary, `~` or named constant may fill a signed type's bits. `x: s8 = 0xff;` is `-1` {#num.20}.
- An expression of decimal literals only, such as `100 + 100`, counts as decimal. `~0` fills a `u64`.
- Division and remainder truncate toward zero: `-7/2` is `-3`, and `-7 % 3` is `-1` {#num.8}.
- A constant division by zero is a compile error, for floats too. A zero variable divisor gives `inf` or `-inf` at run time {#num.12}.
- Integers wrap at their width, so `v: u8 = 255; v += 1` gives `0` {#num.13}. With overflow checks on, they report instead {#num.14}.
- Basic's `S128` and `U128` records and their procedures stay for code written before the built-in types {#num.15}.

## How literals meet other operands

Typing flows up the tree. An untyped literal takes the other operand's type.

- With `w: u16`, `0 - w` is `u16` arithmetic and wraps to `65521`. This holds even when assigned to a `float32`: `f: float32 = 0 - w;` subtracts in `u16`, then converts {#num.16}.
- A literal that doesn't fit the other operand makes the operation `s64`. With `a: u8`, `a + -1`, `a == -1` and `a + 256` are `s64`, and `a == -1` is `false` for `a = 255` {#num.21}.
- A hex or binary literal that fits as a bit pattern keeps the operand's type. `x & 0xffff_fff8` with a `u32` is `u32`.
- The complement of a constant (`~0x7`, `~0`) is a 64-bit pattern that doesn't adapt.
  - Next to a `u8`, `u16`, `u32` or `s32` it makes the operation `s64`, so `y: u32 = x & ~0x7;` is an error. Write `~cast(u32) 7`.
  - Next to a `u64` it is the `u64` pattern.
  - `y: u32 = ~0;` still fills the declared type.
- Two typed integer constants meet in the wider type: `cast(s16) 1 + cast(s32) 2` is `s32`.
- A `float32` operand meeting an untyped float literal stays `float32`. Only a literal whose binary exponent is outside -126..127, such as `1.0e39`, widens the operation to `float64`. A declaration, argument or return taking that as `float32` is an error {#num.22}.
- An integer meeting an untyped float literal gives `float64`. With `n: s64`, `n / 64.0` is `float64`, and `cast(float) n / 64.0` is `float32`.
- A polymorphic `$T` shared by an untyped float literal and a typed float argument takes the typed argument's type. `max(0.0, x)` with `x: float32` is `float32`. Among overloads, a typed argument decides before the literal does.
- An integer and a float meet in the float under every binary operator, comparisons included. `n < x` with `n: s64` and `x: float32` converts `n` to `float32`, as `n + x` does. An untyped literal takes the other side's type.
- A cast is none of these. `cast(T) expr` types `expr` on its own ([casts](casts-and-conversions.md)) {#num.17}.

## 128-bit numbers

`s128` and `u128` are two's-complement integers and `float128` is IEEE binary128 (113-bit significand). Each is 16 bytes, aligned to 16, and passed like C's `__int128` and `_Float128` {#num.23}. They are jaic types: the names are keywords, so an identifier called `s128`, `u128` or `float128` no longer compiles.

```jai
big: u128 = 340282366920938463463374607431768211455;
n: s128 = some_s64;        // implicit: s128 holds every s64
x: float128 = 1;
third := x / 3;            // 0.3333333333333333333333333333333333
back := cast(float64) third;
```

- Implicitly, every integer up to 64 bits converts to `s128`, unsigned ones to `u128`, and every integer up to 64 bits and every float to `float128`. `s64` to `u128`, `s128` or `u128` to a float, and `float128` to a smaller float need a cast {#num.24}.
- `+ - *` wrap, `MIN / -1` is `MIN`, a shift by 128 or more gives `0` (`-1` for a negative `>>`), and overflow checks cover `+ - *` as for other integers {#num.25}.
- A float cast to `s128` or `u128` saturates, and NaN gives `0` {#num.26}.
- An untyped integer literal prefers an `s64` overload over an `s128` one {#num.27}.
- `print` and `formatInt`/`formatFloat` show all the digits; `float128` prints the shortest text that reads back exactly. `string_to_int` parses `s128` and `u128`.

## Half-precision floats

`float16` is IEEE binary16 (11-bit significand, largest finite value 65504), 2 bytes aligned to 2. It is a jaic keyword, and the Float16 module's `Float16` is this type {#num.28}.

```jai
h: float16 = 0.1;          // 0.0999755859375, the nearest half
x: float32 = h * 3;        // float16 arithmetic, then widened without a cast
back := cast(float16) x;   // rounds to nearest, ties to even
bits := cast,force(u16) h; // 0x2e66
```

- Implicitly, a `float16` converts to `float32`, `float64` and `float128`. Into `float16`, only untyped literals and integers of up to 8 bits convert. Anything else needs a cast, which rounds once to nearest, ties to even, from any float or integer type {#num.29}.
- `cast,force` between `float16` and `u16` or `s16` keeps the bits, as between `float128` and `u128`. A conversion keeps a NaN's sign and the top bits of its payload, and makes it quiet {#num.30}.
- A `float16` can't be passed to or returned from a C procedure by value, so pass a pointer. As a C variadic argument it goes as a `double`.
- `print` shows the shortest text that reads back as the same half.

## Runtime support per target

Where the target has no instructions or C runtime routines for an operation, jaic calls its own soft-float in `Runtime_Support` (`stdlib/internal/soft-numbers`):

| Target | `float128` | `float16` | `s128` / `u128` multiply, divide, shift |
|---|---|---|---|
| Linux x64 | libgcc (`__addtf3` and friends) | libgcc (`__extendhfsf2`, `__truncsfhf2`) | native |
| Linux arm64 | libgcc | native | native |
| macOS arm64, Windows arm64 | soft-numbers | native | native on macOS, soft-numbers on Windows |
| macOS x64 | soft-numbers | soft-numbers | native |
| Windows x64, wasm32 | soft-numbers | soft-numbers | soft-numbers |

Integer to `float16` and `float128` to `float16` conversions always use soft-numbers, which rounds them once. The interpreter and constant folding use the same soft-float as the compiled code, so `#run` results match.

## Overflow checks

`Build_Options.arithmetic_overflow_check` is `.OFF` (default), `.NONFATAL` or `.FATAL`. It makes integer `+`, `-`, `*` and their compound forms report results that don't fit {#overflow.1}.

```
file.jai:12: arithmetic overflow computing 250 + 10 as u8: the result does not fit
```

- `__arithmetic_overflow` prints to stderr {#overflow.3}.
- Fatal mode panics {#overflow.4}. `.NONFATAL` continues with the wrapped value {#overflow.5}.
- `#no_aoc` turns the check off for code that overflows on purpose, such as hashes and generators {#overflow.2}. It goes on a procedure, a block `#no_aoc { }`, or `while`, `if`, `for` {#overflow.6}.
- The option applies to workspaces that a metaprogram creates. The program's own workspace keeps the default {#overflow.7}.
- Not checked: constant folding (wraps), unary minus, shifts, pointer arithmetic, floats, compiler-emitted indexing and `#asm` {#overflow.8}.

## Changing it

- 128-bit integers are `TypeKind::WideInt`, and `float128` and `float16` are `TypeKind::WideFloat`. Values live in memory, and each operation is one `Intrinsic::WideInt` or `Intrinsic::Wide`, built in `sema/wide.rs`. `float128_needs_runtime`, `float16_needs_runtime` and `int128_needs_runtime` there pick the targets that call `Runtime_Support`.
- A new wide operation needs the interpreter (`interp/intrinsics.rs`), `jaic-llvm` (`lower/wide.rs`) and a `soft-numbers` entry point. Cranelift hands these functions to LLVM.
- Folding wraps with `int_arith::wrap` ([integer arithmetic](../compiler/integer-arithmetic.md)). Conversions are `implicit_cost` and `scalar_convert` in `sema/convert.rs`. Literal meeting is `literal_meets` in `sema/binary.rs`.
- Untyped constants carry `untyped: true` on `Operand::Const` until `settle_untyped`. Keep that flag in new folding paths, or a literal silently becomes `s64`.
- A new path that lowers `+ - *` must call `emit_overflow_check` and honour `no_aoc`. Stdlib code that overflows on purpose needs `#no_aoc`. `Hash`, `PCG`, `Crc`, `xxHash`, `Random` and `Runtime_Support` have it.
