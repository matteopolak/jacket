# Casts and conversions

Explicit casts, `xx`, implicit conversions and numeric conversions.

## Explicit casts

Casting uses dedicated syntax rather than a call to an intrinsic procedure. The form is `cast(DestinationType, expression)`, which names the destination type first. A cast has high operator precedence: in an expression that divides a cast of `clock` by 90000.0, the cast is applied before the division.[1][2][3][4]

Specifying a modifier flag that is already set is an error. The `no_check` modifier applies to a cast and turns off overflow checking, so a value that does not fit the destination type produces no error.[5][6]

```jai
cast, no_check (Key_Code) #char "D"
```

## Numeric conversions

A cast from a floating-point type to an integer truncates toward zero, so a nonnegative input gives the same integer as `floor`. A value above `2**64` is not kept by a cast to `s64`. A runtime check can be added to each numeric cast at compile time on request.[7][8][9]

## Implicit conversions

The compiler does not implicitly convert an integer variable to a float, so the programmer must write a cast for that conversion. Numeric values may be assigned without a cast to a wider type whenever that type can represent them. A conversion is refused when the destination is too narrow, and also when a signed integer would be converted to an unsigned type.[10][11][12]

Passing an `Action_Icon` value where `u32` is expected yields a type mismatch error. A numeric constant does not convert implicitly into an integer type alias in the case in question. Conversions with a runtime cost are not performed automatically.[13][14][15]

During type checking, an implicit cast may be placed in an expression slot. Jai examines implicit array-to-pointer casts in procedure calls and in assignments. A value of a struct can be converted implicitly to a substruct.[16][17][18]

## Auto casts

The form `xx expression` is an auto cast, and the destination type is deduced by the compiler. An AutoCast is handled as though a cast had been spelled out, so an AutoCast with no known conversion between the types is rejected.[2][19][20]

An AutoCast is available for pairs of types that a cast may legitimately connect, but two structs passed by value are excluded. An AutoCast used to infer a declaration's type is an error reported at that declaration.[21][22]

## Boolean conversions

Applying `!!` to an integer yields a `bool`: nonzero inputs produce true, and zero produces false. Integer literals with values `1` and `0` are accepted by `xx` where a `bool` is expected.[23][24]

```jai
foo : bool = xx 1;
bar : bool = xx 0;
```

Casting an array to `bool` is resolved during compilation when the array is known at compile time. An empty array converts to `false` under a `bool` cast, and a nonempty array converts to `true`. The array-to-bool conversion never happens implicitly: a procedure parameter of type `bool` rejects an array argument at compile time.[25][26][27]

## Pointer casts

A pointer cast makes an address be treated as pointing to another type. Retargeting a pointer from `float` to `uint32` leaves the value in memory unchanged. The compiler accepts a cast from a pointer to an array type, but the result of such a cast may be incorrect. Such a cast copies the array onto the stack, so changes to the copy do not modify the data the original pointer refers to.[28][29][30][31]

An integer can be cast to a pointer. A pointer to `Type_Info` can be cast to `Type_Info_Pointer`. The result of casting a constant pointer to an integer remains a constant. A relative pointer converted to the integer type used for its storage yields the integer held inside that pointer.[32][33][34][35]

## Casts to any

A cast to `any` records the type information required to handle the original value. A `Variant` converted to `Any` produces an `Any` holding the variant's own type_info, not the type_info of its base type.[36][37]

[1]: @jblow-stream-2021-03-21-morning-compiler-programming 2:53:50
[2]: @reddit-2026-03-13-how-would-you-describe-compare-jais-oa6a9hu
[3]: @jblow-stream-2022-03-14-ui-situation 1:42:43
[4]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 0:55:41
[5]: @jblow-stream-2022-07-31-value-go-brrrrrrr 1:43:23
[6]: @jblow-stream-2021-05-15-bugsnax-from-mailbag 0:24:56
[7]: @jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math 2:17:01
[8]: @jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math 0:53:15
[9]: @jblow-stream-2019-09-04-compiler-pro-gramming-important-safety-features 0:28:41
[10]: @jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-2 2:20:29
[11]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:29:49
[12]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:30:13
[13]: @jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long 3:46:02
[14]: @jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead 1:53:40
[15]: @jblow-stream-2019-01-29-compiler-demo 0:45:09
[16]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4 1:13:50
[17]: @jblow-stream-2021-03-22-metaprogram-stuff 0:12:36
[18]: @jblow-stream-2019-01-29-new-years-streamve-compiler-programming 2:12:31
[19]: @jblow-stream-2019-01-29-game-engine-programming-sound-hud 1:07:18
[20]: @jblow-2018-07-26-game-engine-programming-sound-hud 0:59:23
[21]: @jblow-2017-02-07-compiler-debugging-x64-stuff-implicit-cast 2:40:17
[22]: @jblow-2015-04-24-auto-cast 1:20:19
[23]: @reddit-2024-02-20-can-booleans-be-declared-as-0-krc9zlx
[24]: @beattiecameron/gltf_parser modules/jaison/module.jai:262
[25]: @jblow-2018-02-13-demo-arguments-after-varargs-array-bool 0:08:22
[26]: @jblow-2018-02-13-demo-arguments-after-varargs-array-bool 0:07:08
[27]: @jblow-2018-02-13-demo-arguments-after-varargs-array-bool 0:07:18
[28]: @steven-mccauley-2026-11-22-learning-jai-programming-episode-5 1:04:41
[29]: @tsoding-daily-2023-02-22-i-thought-this-was-impossible-without 0:22:11
[30]: @jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party 0:08:57
[31]: @jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party 0:44:38
[32]: @jblow-stream-2019-01-29-christmastream-compiler-programming-1 6:24:56
[33]: @valigo-2026-05-19-world-not-ready-jai 0:44:46
[34]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 7:39:24
[35]: @jblow-stream-2022-01-10-delivering-value-people 1:31:08
[36]: @jblow-stream-2019-01-29-compiler-programming-splitting-atom-table-remove 3:45:36
[37]: @jblow-stream-2021-12-19-delivering-value-people-short-stream 0:57:19
