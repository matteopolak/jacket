# Casts and conversions

Use `cast(T) x` to convert a value to type `T`. Use `xx x` to let the context pick `T`, and `x.(T)` for the postfix form. The modifiers `no_check`, `trunc` and `force` change what the cast does with bits that do not fit.

```jai
small := cast,no_check(u8) wide;     // u16 298 -> 42
t := cast,trunc(u8) 256;             // 0
x: u8 = xx,trunc 298;                // 42, target from the declaration
p := (42).(u8);  q := big.(u32, trunc);   // postfix forms 
bits := cast,force(u32) f;           // reinterprets float bits
```

The values in the comments are what the example produces {#cast.1}. The postfix form takes modifiers after the type {#cast.9}.

## Integers, floats, bool

- A narrowing cast, or any change of sign, is checked at runtime. `cast,trunc` and `cast,no_check` keep the low bits instead: `cast,trunc(u8) w` with `w := 300` is `44` {#cast.2}.
- Without the check, a value is sign- or zero-extended and then reinterpreted. `cast,no_check(u64)` of `s8 -1` is the `u64` maximum {#cast.4}.
- A target that holds every source value is not checked (`u8` to `s16`, `s32` to `s64`).
- A negative value cast to any unsigned type fails. An unsigned value above the signed maximum fails when cast to a signed type {#cast.32}. Code that wants the bits, such as hashing, writes `no_check`.
- Float to integer truncates toward zero: `cast(s64) -3.99` is `-3` {#cast.3}. The result saturates at the target range, and `NaN` becomes `0`.
- Integer to float rounds once, to nearest even.
- `cast,force` between a same-size integer and float reinterprets the bits {#cast.5}.
- A number, enum or pointer cast to `bool` compares with zero {#cast.7}. The result is exactly `true` or `false`, so `!cast(bool) 2` is false {#cast.22}. `cast(bool) ""` is false {#cast.6}.

## Pointers, strings, enums

- Pointers and integers convert both ways, so `cast(*u8) 0 == null` {#cast.23}. Integer constants cast to pointers fold to constants {#cast.24}.
- `pointer & int`, `|` and `^` keep the pointer type. Allocator masks such as `cast(u64) p & MASK` work {#cast.21}.
- `*void` converts implicitly to and from any pointer: `p: *T = alloc(size_of(T));` {#cast.8}.
- A string literal converts to `*u8`. A `string` variable does not {#cast.25}.
- String literals also convert to `#type,distinct` and `#type,isa` string variants {#cast.26}.
- `.[...]` literals take an expected distinct array type of the same shape {#cast.27}.

## Bounds checks

`Build_Options.cast_bounds_check` is `.FATAL` (default), `.NONFATAL` or `.OFF`. Like the other checks, it applies to workspaces that a metaprogram creates.

```
cast.jai:3:5: error: runtime error: cast of 300 to `u8` overflows
help: `u8` holds 0 to 255; write `cast,trunc(u8)` (or `xx,trunc`) to keep the low bits, or `cast,no_check(u8)` to skip the check
```

- `.NONFATAL` warns on stderr and keeps the low bits. `.OFF` keeps them silently {#cast.33}.
- `xx` is checked like `cast`. `trunc`, `no_check`, `force`, enums and pointers skip the check {#cast.34}.
- Constants are checked at compile time. `cast(u8) 300` and `cast(u8) -1` are errors, and `cast,trunc(u8) 300` is `44` {#cast.35}.
- A hex, binary, `~` or named constant may fill a signed type's bits. `cast(s8) 0xff` is `-1`, but `cast(s8) 255` is an error.
- A named negative constant is checked like its literal: with `X :: -1`, `cast(u64) X` is an error, as `cast(u64) -1` is.

## `xx` and types from context

Some values have no type of their own: `.NAME`, `.{...}`, `.[...]`, bare `xx`, an untyped number, `null`, and an `ifx` or arithmetic built from those. Such a value takes its type from one of two places:

- A target: a declaration, parameter, return or cast.
- A sibling: the other `ifx` arm, the other operand, or a candidate overload's parameter.

Rules:

- `xx a == b` casts `a` to `b`'s type {#cast.11}.
- As a call argument, `xx a | b` (also `&`, `^`) takes the parameter's type, and the other operand follows {#cast.12}.
- An untyped struct literal in arithmetic does the same. `f(.{300, -1} * scale)` builds the parameter's `Vector2` and uses its `operator *` {#cast.10}.
- The type that the whole expression converts to is not a sibling. In `target = xx (xx a + n);` the addition happens in `n`'s type, then the outer `xx` converts.
- A float target does not reach the operands of `&`, `|`, `^` and `%`. In `f: float32 = (ifx c then a else b) & mask;` with `s16` arms, the expression computes in `s16` {#cast.31}.
- Between overloads, a bare `xx` argument prefers a scalar parameter to an array or slice parameter {#cast.37}.

## A cast does not type its operand

`cast(T) expr` types `expr` bottom-up, then converts {#cast.29}.

- With `w: u16 = 15`, `cast(float32) (0 - w)` subtracts in `u16` and converts `65521`.
- With `x: s8 = 100`, `cast(s32) (x + 100)` wraps to `-56` before widening.

Only untyped operands take the cast's type. These are a bare `.NAME`, untyped `.{}` and `.[]`, and operators over those, as in `cast(Flags) (.A | .B)`. A bare number stays an untyped constant that folds at the target, so `cast(float32) (1 / 3)` is `0` {#cast.30}.

## `ifx` typing

- Arms must agree on a type, even for a constant `c`. `ifx c then 1 else "a"` is an error.
- An arm that needs an expected type (`.B`, `.{}`) takes the other arm's type.
- Arms of one type keep that type under a wider target, so arithmetic on the `ifx` wraps in it. With `s8` arms, `r: s64 = (ifx c then a else b) * a;` multiplies in `s8`. A target widens only arms of different types {#cast.38}.
- Two untyped integer constants take an unsigned target when both fit: `x: u32 = ifx c then 1 else 0;`. If one does not fit, the error is `constant 300 does not fit in u8`.
- With no expected type, `ifx` takes the else type when only the then value converts to it. Otherwise it takes the then type {#cast.13}.
- Constant arms are an `s64` unless an unsigned or float type is wanted. So `return ifx c then 1 else 2;` from an `s32` procedure is an `implicit-narrowing` error. Write `cast(s32) ifx ..` instead {#cast.36}.
- A call whose single result has exactly the base type of an `#type,isa` argument returns the variant {#cast.28}.

## Reach of a prefix cast

A prefix `cast(T)` or `xx` takes postfix and bitwise/shift operators into its operand. Looser operators apply to the result.

| After the operand | Applies to | Example |
| --- | --- | --- |
| `.` `[]` `()` `.*` | operand | `cast(float) p.x / 2` is `(cast(float) p.x) / 2` {#cast.16} |
| `&` `\|` `^` `<<` `>>` `<<<` `>>>` | operand | `cast(float) (hex >> 16) & 0xFF` casts the masked value {#cast.17} |
| `+ - * / %` | result | `cast(*u8) p + 1` is `(cast(*u8) p) + 1` {#cast.18} |
| comparisons, `&&` `\|\|` | result | `cast(u8) n < 300` compares a `u8` {#cast.19} |

So `cast(u32) b << 4 | 1` is `cast(u32) ((b << 4) | 1)` {#cast.20}. To widen first, write `(cast(u32) b) << 16`.

A comma after a cast keyword is a modifier, so `(-cast,no_check(int) x)` is one expression {#cast.14}.

## Changing it

- Conversions live in `sema/convert.rs` (`explicit_cast`, `implicit_cost`, `emit_cast_check`). Implicit cost also decides overload winners.
- Constants fold at the top of `explicit_cast`. Change that and the runtime path together.
- Cast reach is `CAST_PREC` in the parser. Moving it needs `tests/compiler/regressions/cast-operand-precedence.jai` updated.
- Widening `cast_operand_needs_target` in `sema/expr.rs` brings back top-down typing of operands.
