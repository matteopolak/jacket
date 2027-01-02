# Type inference

A declaration or expression without a written type takes one from its value or from its context.

## Declarations

A declaration that gives no explicit type has its type inferred by the compiler, and if the type cannot be inferred, the compiler reports an error.[1][2]

### Variables and constants

`foo := 5` declares a variable whose type the compiler infers as an integer.[3]

```jai
foo := 5;     // s64
```

`foo :: 5` declares an integer constant.[3]

```jai
foo :: 5;
```

A variable, parameter or member inferred from an untyped float constant is a `float32`, as `x` is in `x := 1.0;` and `opacity := 1.0` is in a parameter list. A constant declared as `X :: 1.0;` stays untyped, keeps `float64` precision and takes the type its context asks for. A `0h` bit pattern is typed by its width instead: 4 digits give `float16`, 8 `float32`, 16 `float64` and 32 `float128`.

```jai
x := 1.0      // float32
X :: 1.0      // untyped constant
```

### Comma-separated declarations

A comma-separated declaration without types is split into one declaration per name, and each variable infers its own type from the corresponding value or return value.[4]

## When types are inferred

Inferring types goes together with type checking, specializing polymorphic procedures and resolving overloads. If an expression's type depends on an identifier that is not resolved yet, its type is inferred once that identifier has been resolved.[5][6]

## Integer and numeric values

An integer with no other type constraint takes the default integer type, `s64`, and a numeric constant passed to a procedure takes the type of the parameter.[7][8]

### Integer constants

A constant declared as a decimal number (`COUNT :: 40000;`, or arithmetic on such constants) converts like the literal: it does not fill the sign bit of a smaller signed type. `c: s16 = COUNT;` is an error, and `x + BX` is 223 for `x: s8 = 3; BX :: 220;`. A constant written in hex or binary, with shifts or bit operators, or as a `#char` names its bits and may fill the sign bit. An explicit `cast` takes the bits of either.

A constant of type `s64` with the high bit set, such as `MAX :: 0xFFFF_FFFF_FFFF_FFFF;`, is -1 wherever it is used as an `s64`, a float, an array size or a `$T` argument, and in `#if`, where `MAX > 0` is false. An unsigned type, or an integer wider than 64 bits, takes the result of the same arithmetic on the numbers written, named or not, so `TENTH :: MAX / 10;` gives `u: u64 = TENTH;` 1844674407370955161, while `s: s64 = TENTH;` is 0. A result that does not fit is a compile error.

### Integers computed by `#run`

An integer a `#run` computed converts like a literal but has a type of its own, whether or not a constant names it (`N :: #run -> u32 { ... };`). Where it meets a literal, the result takes its type, in either order, when the literal fits, and `s64` otherwise: `0 + N`, `.[0, N]`, `min(0, N)` and `ifx c then 0 else N` are all `u32`. Between overloads it goes first to a parameter of its type, then to one its type converts to (`u64` over `u16` for a `u32`). Two computed integers meet in the wider type, and a folded result that type does not hold is an `s64`. A parameter written with an integer type (`$N: u32`) has that type in the same way, and a parameter that takes a computed integer keeps it.

### Complement

`~` of a constant without a type takes the type it is used with and sets all its bits, whether the constant is named (`ALL :: ~0;`) or not: -1 in a signed type, the maximum in an unsigned one, and the `s64` -1 where nothing gives a type. `~3` is every bit but the low two in any of them, and in a comparison it takes the other side's type. An arithmetic or bitwise operator with a narrower operand widens to `s64`, as beside `-4` (`x & ~3` is an `s64` for a `u32` or `s32` `x`). A value that would lose more than the repeated sign bits does not fit, as `~256` does not in a `u8`.

## Procedures

A procedure written with a header states its return types; they are not inferred from the body. A quick lambda such as `square :: x => x * x;` infers its types from each use.[9][10]

## Extensions

[Float constant extensions](../extensions/float-constant-extensions.md): the type an untyped float constant gets when nothing else types it.

[1]: @valigo-2026-06-16-power-simplicity-jai 0:15:49
[2]: @jblow-stream-2020-01-08-programming-compiler-stuff 1:34:30
[3]: @reddit-2020-05-01-jai-faq-gbp7bv
[4]: @jblow-2015-03-10-arguments-return-values 0:40:15
[5]: @jblow-2017-02-04-livestream-compiler-debugging 0:01:07
[6]: @jblow-2017-01-22-pre-stream-q-before-demo-renamers 0:11:58
[7]: @jblow-2015-08-05-demo-bounds-check-here-strings-overloading 1:21:32
[8]: @jblow-2018-02-05-super-stream-sunday-more-compiler-debugging 2:19:41
[9]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 2:03:33
[10]: @jblow-stream-2019-01-29-robustness-weird-polymorphism-cases 0:48:21
