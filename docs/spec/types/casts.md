# Casts and conversions

Explicit casts, `xx`, implicit conversions and numeric conversions.

## Cast syntax

An expression is cast with the form `cast(DestinationType, expression)`. The `cast` keyword is special syntax, not a compiler intrinsic procedure, and it binds tightly enough to have high operator precedence.[1][2][3]

## Numeric conversions

A value greater than `2**64` is not preserved when it is cast to `s64`. A floating-point value cast to an integer type rounds toward zero; when the value is nonnegative, the result equals its floor.[4][5][6]

```jai
j := cast(s64) (x/PI04);
```

### Runtime checks and cast modifiers

Every numeric cast can receive a runtime check when that check is requested at compile time. Giving the same cast modifier flag more than once is an error. A cast marked with `no_check` turns off overflow checking, so a value that does not fit the destination produces no error.[7][8][9]

```jai
cast, no_check (Key_Code) #char "D"
```

## Casts to any

A cast of a value to `any` stores that value's type information with it. When a `Variant` is cast to `any`, the resulting `any` carries the Variant's concrete type information, not that of its base type.[10][11]

## Pointer casts

A pointer cast makes the compiler regard a memory location as holding a value of another type. A cast of a `float` pointer to a `uint32` pointer makes the compiler interpret the bits behind it under the new type, and the stored value is left unchanged.[12][13][14]

The compiler accepts a cast from an integer to a pointer, and a pointer to `Type_Info` can be cast to `Type_Info_Pointer`. A relative pointer converted to its underlying integer type produces the integer held inside it.[15][16][17]

The compiler accepts casts from a pointer to an array type. Such a cast produces a stack-allocated duplicate of the array, so writes to the duplicate leave the data at the original pointer unchanged.[18][19]

## Auto casts

The auto cast is written `xx expression`, and the compiler infers its destination type. It is handled as though an explicit cast had been written, so the compiler must know how to convert between the two types, and it rejects the cast when no such conversion is known. An auto cast applies between types that can legitimately be cast, but not between two structs passed by value. A declaration whose inferred type comes from an auto cast produces a compile error at that declaration.[1][20][21][22][23]

## Casts to bool

Applied to the literals 1 and 0, `xx` produces a `bool`. Applying `!!` to an integer yields a `bool`. Any nonzero value becomes true, and zero becomes false.[24]

```jai
foo : bool = !!1;
bar : bool = !!0;
```

An array cast to `bool` is false when it is empty and true otherwise. When the array's contents are known at compile time, the cast is evaluated at compile time. An array-to-`bool` cast is never applied implicitly when an array is passed to a procedure expecting `bool`, and that use is a compile-time error.[25][26][27]

## Implicit conversions

Jai does not implicitly convert an integer to a float; the programmer must request that cast explicitly. The compiler never carries out, on its own, a conversion that costs something at runtime.[28][29][30]

A numeric literal or variable converts implicitly into a wider type whenever that wider type has room for its value. Conversion is refused when the destination is too small, and a signed integer is refused when converted to an unsigned type. A literal needs no cast where a typed variable would need one. Passing an `Action_Icon` where a `u32` is expected is a type mismatch error.[31][32][33][34]

The type checker may insert an implicit cast at an expression position. An array is implicitly cast to a pointer, and Jai checks that conversion in procedure calls and in assignments. A cast that is not an easy cast remains explicit rather than being hidden as an implicit conversion.[35][36][37]

The compiler converts a value to a substruct type without a cast written in the source. A numeric constant is not accepted when implicitly converted to an alias of an integer type.[38][39]

[1]: @reddit-2026-03-13-how-would-you-describe-compare-jais-oa6a9hu
[2]: @jblow-stream-2021-03-21-morning-compiler-programming 2:53:50
[3]: @jblow-stream-2022-03-14-ui-situation 1:42:43
[4]: @jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math 2:17:01
[5]: @jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math 0:24:31
[6]: @jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math 0:25:45
[7]: @jblow-stream-2019-09-04-compiler-pro-gramming-important-safety-features 0:28:41
[8]: @jblow-stream-2022-07-31-value-go-brrrrrrr 1:43:23
[9]: @jblow-stream-2021-05-15-bugsnax-from-mailbag 0:24:56
[10]: @jblow-stream-2019-01-29-compiler-programming-splitting-atom-table-remove 3:45:36
[11]: @jblow-stream-2021-12-19-delivering-value-people-short-stream 0:57:19
[12]: @steven-mccauley-2026-11-22-learning-jai-programming-episode-5 1:04:41
[13]: @tsoding-daily-2023-02-22-i-thought-this-was-impossible-without 0:22:14
[14]: @tsoding-daily-2023-02-22-i-thought-this-was-impossible-without 0:22:11
[15]: @jblow-stream-2019-01-29-christmastream-compiler-programming-1 6:24:56
[16]: @valigo-2026-05-19-world-not-ready-jai 0:44:46
[17]: @jblow-stream-2022-01-10-delivering-value-people 1:31:08
[18]: @jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party 0:08:57
[19]: @jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party 0:44:38
[20]: @jblow-stream-2019-01-29-game-engine-programming-sound-hud 1:07:18
[21]: @jblow-2018-07-26-game-engine-programming-sound-hud 0:59:23
[22]: @jblow-2017-02-07-compiler-debugging-x64-stuff-implicit-cast 2:40:17
[23]: @jblow-2015-04-24-auto-cast 1:20:19
[24]: @reddit-2024-02-20-can-booleans-be-declared-as-0-krc9zlx
[25]: @jblow-2018-02-13-demo-arguments-after-varargs-array-bool 0:07:08
[26]: @jblow-2018-02-13-demo-arguments-after-varargs-array-bool 0:08:22
[27]: @jblow-2018-02-13-demo-arguments-after-varargs-array-bool 0:07:18
[28]: @jblow-2018-02-05-super-stream-sunday-more-compiler-debugging 2:17:23
[29]: @jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-2 2:20:29
[30]: @jblow-stream-2019-01-29-compiler-demo 0:45:09
[31]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:29:49
[32]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:30:13
[33]: @jblow-stream-2022-11-01-delivering-value-people 0:38:03
[34]: @jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long 3:46:02
[35]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4 1:13:50
[36]: @jblow-stream-2021-03-22-metaprogram-stuff 0:12:36
[37]: @jblow-stream-2019-01-29-super-stream-sunday-launcher-box 0:30:49
[38]: @jblow-stream-2019-01-29-new-years-streamve-compiler-programming 2:12:31
[39]: @jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead 1:53:40
