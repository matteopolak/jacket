# Type inference

How the compiler infers the type of a declaration or expression.

## Declarations

A declaration that gives no explicit type has its type inferred by the compiler. If the type of a declaration cannot be inferred, the compiler reports an error.[1][2]

### Variables and constants

The statement `foo := 5` declares a variable and gives it an integer type that the compiler infers. The example below shows a variable declaration whose type is inferred as integer.[3]

```jai
foo := 5      // is inferred as an integer
```

Writing `foo :: 5` creates a constant, and the compiler infers that constant's type as integer. The example below shows a constant declaration whose type is inferred as integer.[3]

```jai
foo :: 5      // is a constant inferred as an integer
```

A variable, parameter or member inferred from an untyped float constant is a `float32` (`x := 1.0;`, `opacity := 1.0` in a parameter list). A constant (`X :: 1.0;`) stays untyped, keeps `float64` precision and takes the type its context asks for. See [untyped float constants](../../extensions/float-locals.md). A `0h` bit pattern is typed by its width instead (4 digits `float16`, 8 `float32`, 16 `float64`, 32 `float128`).

```jai
x := 1.0      // float32
X :: 1.0      // untyped constant
```

### Comma-separated declarations

A comma-separated declaration without explicit types is split into separate declarations at the syntax level. Each variable receives its own inferred type, taken from the return value that corresponds to it.[4]

## Inference phase

The inference phase type-checks code, triggers specialization of polymorphic procedures, and resolves overloads. If an expression's type depends on an identifier that is still being resolved, inference of that expression pauses until the identifier is resolved and then continues.[5][6]

## Integer and numeric values

An integer value that has no further type constraints is eventually cast to the default integer type, which is a signed 64-bit integer. The type of a numeric constant is inferred from the type that a call argument expects.[7][8]

A constant of type `s64` with the high bit set, such as `MAX :: 0xFFFF_FFFF_FFFF_FFFF;`, is -1 wherever it is used as an `s64`, a float, an array size or a `$T` argument, and in `#if`: `MAX > 0` is false. An unsigned type, or an integer wider than 64 bits, takes the result of the same arithmetic on the numbers written, named or not, so `TENTH :: MAX / 10;` gives `u: u64 = TENTH;` 1844674407370955161, while `s: s64 = TENTH;` is 0. A result that does not fit is a compile error.

An integer a `#run` computed converts like a literal but has a type of its own, whether it is named by a constant or not (`N :: #run -> u32 { ... };`). Where it meets a literal, the result takes its type, in either order, when the literal fits, and `s64` otherwise: `0 + N`, `.[0, N]`, `min(0, N)` and `ifx c then 0 else N` are all `u32`. Two computed integers meet in the wider type, and a folded result that type does not hold is an `s64`. A parameter written with an integer type (`$N: u32`) has that type in the same way, and a parameter that takes a computed integer keeps it.

`~` of a constant without a type takes the type it is used with and sets all its bits, whether it is named (`ALL :: ~0;`) or not: -1 in a signed type, the maximum in an unsigned one, and the `s64` -1 where nothing gives a type. `~3` is every bit but the low two in any of them. In a comparison it takes the other side's type. An arithmetic or bitwise operator with a narrower operand widens to `s64`, as beside `-4` (`x & ~3` is an `s64` for a `u32` or `s32` `x`). A value that would lose more than the repeated sign bits does not fit (`~256` in a `u8`).
A constant declared as a decimal number (`COUNT :: 40000;`, or arithmetic on such constants) converts like the literal: it does not fill the sign bit of a smaller signed type. `c: s16 = COUNT;` is an error, and `x + BX` is 223 for `x: s8 = 3; BX :: 220;`. A constant written in hex or binary, with shifts or bit operators, or as a `#char` names its bits and may fill the sign bit. An explicit `cast` takes the bits of either.

## Expressions

Downward inference applies to struct array literals but not to binary OR expressions. A value on one branch of a hierarchy, such as `mask`, imposes no cast on the expression `1 << bit`.[9][10]

## Procedures

Procedure return types are not inferred from procedure bodies. Inference of procedure types follows from procedure substitution and is not applied in every direction.[11][12]

[1]: @valigo-2026-06-16-power-simplicity-jai 0:15:49
[2]: @jblow-stream-2020-01-08-programming-compiler-stuff 1:34:30
[3]: @reddit-2020-05-01-jai-faq-gbp7bv
[4]: @jblow-2015-03-10-arguments-return-values 0:40:15
[5]: @jblow-2017-02-04-livestream-compiler-debugging 0:01:07
[6]: @jblow-2017-01-22-pre-stream-q-before-demo-renamers 0:11:58
[7]: @jblow-2015-08-05-demo-bounds-check-here-strings-overloading 1:21:32
[8]: @jblow-2018-02-05-super-stream-sunday-more-compiler-debugging 2:19:41
[9]: @jblow-stream-2023-02-18-compiler-q-people 2:48:38
[10]: @reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1 96
[11]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 2:03:33
[12]: @jblow-stream-2019-01-29-robustness-weird-polymorphism-cases 0:48:21
