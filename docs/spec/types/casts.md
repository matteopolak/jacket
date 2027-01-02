# Casts and conversions

A value changes type through a written cast, an auto cast or, in a few cases, an implicit conversion.

## Explicit casts

A cast is written `cast(T) value`, with the destination type first; `cast(T, value)` is accepted too. It is part of the language rather than a procedure. A cast binds more tightly than arithmetic: in an expression that divides a cast of `clock` by 90000.0, the cast is applied before the division.[1][2][3][4] It binds more loosely than a bit shift and more loosely than `&`, so `cast(u8) x >> 2` shifts first.[5][6][7][5][6]

Modifiers follow `cast` after a comma. `no_check` turns off the overflow check, so a value that does not fit the destination type produces no error, and `trunc` keeps the low bits. Without a modifier, a cast that loses bits stops the program. Writing the same modifier twice is an error.[8][9]

```jai
key := cast,no_check(Key_Code) #char "D";
```

## Numeric conversions

A cast from a floating-point type to an integer truncates toward zero, so a nonnegative input gives the same integer as `floor`. A value too large for `s64` is not preserved by a cast to it.[10][11]

## Implicit conversions

An integer variable converts implicitly to a float in one place: as an operand of a binary operator whose other operand is a float, so `count * 1.5` needs no cast.[12][13][14] An assignment or an argument does not convert it, so it needs a cast there.[12][15][16]

```jai
count := 3;
scaled := count * 1.5;              // 4.5
total: float = cast(float) count;   // `total: float = count;` is a type mismatch
```

A numeric value converts implicitly to a wider type that can represent all its values. A conversion is refused when the destination is narrower, and also from a signed to an unsigned type.[15][17][18]

An enum value does not convert implicitly to an integer, so passing one where `u32` is expected is a type mismatch. Other conversions with a run-time cost are not performed automatically either.[19][20]

Some conversions are implicit: a fixed-size array converts to a view or a pointer to its elements, and a struct converts to the struct it holds with `#as`.[21][22][23] In the same way, a `*Bar` converts to a `*Foo` when `Bar` has an `#as` member of type `Foo`.[7]

## Auto casts

The form `xx expression` is an auto cast: the compiler takes the destination type from the context. It is handled like a written cast, so an auto cast between types with no conversion is rejected.[2][24][25]

An auto cast works for the pairs of types that a written cast can connect, except two structs passed by value. An auto cast used to infer the type of a declaration is an error.[26][27]

## Boolean conversions

Applying `!!` to an integer yields a `bool`, true when it is nonzero. `xx` converts an integer to `bool` where one is expected.[28][29]

```jai
foo : bool = xx 1;
bar : bool = xx 0;
```

Casting an array to `bool` gives `false` for an empty array and `true` otherwise, and is resolved during compilation when the array is constant. The conversion is never implicit: passing an array to a `bool` parameter is an error.[30][31][32]

## Pointer casts

A pointer cast makes the same address be treated as pointing to another type, so changing a pointer from `*float32` to `*u32` leaves the memory unchanged.[33][34]

An integer can be cast to a pointer. A pointer to `Type_Info` can be cast to a pointer to one of its variants, such as `*Type_Info_Pointer`, and casting a constant pointer to an integer gives a constant.[35][36][37]

## Casts to any

A conversion to `Any` records the type information needed to handle the original value. A value of a `#type,distinct` type keeps its own type information in the `Any`, not that of its base type.[38][39]

[1]: @jblow-stream-2021-03-21-morning-compiler-programming 2:53:50
[2]: @reddit-2026-03-13-how-would-you-describe-compare-jais-oa6a9hu
[3]: @jblow-stream-2022-03-14-ui-situation 1:42:43
[4]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 0:55:41
[5]: @jblow-stream-2020-12-04-improve-compiler-libraries 5:50:26
[6]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 0:06:40
[7]: @valigo-2026-06-16-power-simplicity-jai 0:32:43
[8]: @jblow-stream-2022-07-31-value-go-brrrrrrr 1:43:23
[9]: @jblow-stream-2021-05-15-bugsnax-from-mailbag 0:24:56
[10]: @jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math 2:17:01
[11]: @jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math 0:53:15
[12]: @jblow-stream-2020-12-04-compiler-lets-do-math-functions-then 0:23:30
[13]: @jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery 1:46:56
[14]: @awayofmusic/awayofmusic thegame_shared_library.jai:3864
[15]: @jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-2 2:20:29
[16]: @jblow-2015-08-05-demo-bounds-check-here-strings-overloading 1:17:36
[17]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:29:49
[18]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:30:13
[19]: @jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long 3:46:02
[20]: @jblow-stream-2019-01-29-compiler-demo 0:45:09
[21]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4 1:13:50
[22]: @jblow-stream-2021-03-22-metaprogram-stuff 0:12:36
[23]: @jblow-stream-2019-01-29-new-years-streamve-compiler-programming 2:12:31
[24]: @jblow-stream-2019-01-29-game-engine-programming-sound-hud 1:07:18
[25]: @jblow-2018-07-26-game-engine-programming-sound-hud 0:59:23
[26]: @jblow-2017-02-07-compiler-debugging-x64-stuff-implicit-cast 2:40:17
[27]: @jblow-2015-04-24-auto-cast 1:20:19
[28]: @reddit-2024-02-20-can-booleans-be-declared-as-0-krc9zlx
[29]: @beattiecameron/gltf_parser modules/jaison/module.jai:262
[30]: @jblow-2018-02-13-demo-arguments-after-varargs-array-bool 0:08:22
[31]: @jblow-2018-02-13-demo-arguments-after-varargs-array-bool 0:07:08
[32]: @jblow-2018-02-13-demo-arguments-after-varargs-array-bool 0:07:18
[33]: @steven-mccauley-2026-11-22-learning-jai-programming-episode-5 1:04:41
[34]: @tsoding-daily-2023-02-22-i-thought-this-was-impossible-without 0:22:11
[35]: @jblow-stream-2019-01-29-christmastream-compiler-programming-1 6:24:56
[36]: @valigo-2026-05-19-world-not-ready-jai 0:44:46
[37]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 7:39:24
[38]: @jblow-stream-2019-01-29-compiler-programming-splitting-atom-table-remove 3:45:36
[39]: @jblow-stream-2021-12-19-delivering-value-people-short-stream 0:57:19
