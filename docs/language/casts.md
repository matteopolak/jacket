# Casts and conversions

Explicit casts, `xx`, implicit conversions and numeric conversions.

## Cast syntax

A cast is written with the `cast` keyword, followed by parentheses that contain the destination type, a comma, and the expression to convert. The language treats a cast as special syntax, not as a compiler intrinsic procedure. A cast binds tightly enough to have high operator precedence. The form with placeholder names is shown below. [@reddit-2026-03-13-how-would-you-describe-compare-jais-oa6a9hu] [@jblow-stream-2021-03-21-morning-compiler-programming, 2:53:50] [@jblow-stream-2022-03-14-ui-situation, 1:42:43]

```jai
cast(DestinationType, expression)
```

## Cast modifiers

A modifier follows the `cast` keyword after a comma. The `no_check` modifier turns off overflow checking, so a value that cannot be represented in the destination type raises no error. A redundant cast modifier flag is reported as an error. A `no_check` cast of `#char "D"` to `Key_Code` is written as shown below. [@jblow-stream-2022-07-31-value-go-brrrrrrr, 1:43:23] [@jblow-stream-2021-05-15-bugsnax-from-mailbag, 0:24:56]

```jai
cast, no_check (Key_Code) #char "D"
```

## Numeric conversions

Converting a floating-point quantity to an integer type rounds toward zero, so for a nonnegative value the result equals its floor. A cast to `s64` does not preserve inputs greater than `2**64`. A compile-time request makes the compiler add a runtime check to every numeric cast. [@jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math, 2:17:01] [@jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math, 0:24:31] [@jblow-stream-2019-09-04-compiler-pro-gramming-important-safety-features, 0:28:41]

## Implicit conversions

The compiler rejects an implicit conversion from an integer to a float, so converting an integer variable to a float requires an explicit cast written by the programmer. Conversions carrying a runtime cost never happen automatically. [@jblow-2015-03-10-arguments-return-values, 0:27:55] [@jblow-2018-02-05-super-stream-sunday-more-compiler-debugging, 2:17:23] [@jblow-stream-2019-01-29-compiler-demo, 0:45:09]

A numeric literal or variable may be assigned implicitly to a larger type when that type can accommodate it. A numeric literal needs no cast in places where a typed variable needs one. Converting a signed integer to an unsigned type is refused, as is any conversion whose destination cannot hold the value. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:29:49] [@jblow-stream-2022-11-01-delivering-value-people, 0:38:03] [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:30:13]

During type checking, an implicit cast may be placed at an expression position. The compiler checks for implicit array-to-pointer casts in procedure calls and assignments. A value converts automatically down to a substruct. The compiler refuses to implicitly convert a numeric constant into an integer type alias in that scenario. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4, 1:13:50] [@jblow-stream-2021-03-22-metaprogram-stuff, 0:12:36] [@jblow-stream-2019-01-29-new-years-streamve-compiler-programming, 2:12:31] [@jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead, 1:53:40]

## Auto casts

The form `xx expression` is the auto cast, and the destination type is inferred by the compiler. Applying `!!` to an integer produces a `bool`, and nonzero inputs produce true. Applied to the integer literals `1` and `0`, `xx` yields a `bool`. [@reddit-2026-03-13-how-would-you-describe-compare-jais-oa6a9hu] [@reddit-2024-02-20-can-booleans-be-declared-as-0-krc9zlx]

```jai
foo : bool = xx 1;
bar : bool = xx 0;
```

An AutoCast acts as though an explicit cast were written, so the compiler rejects an AutoCast between types for which no known conversion exists. An AutoCast is accepted for types that may validly be converted, while two struct types passed by value cannot yet be converted this way. An error is reported at a declaration whose inferred type is AutoCast. [@jblow-stream-2019-01-29-game-engine-programming-sound-hud, 1:07:18] [@jblow-2018-07-26-game-engine-programming-sound-hud, 0:59:23] [@jblow-2017-02-07-compiler-debugging-x64-stuff-implicit-cast, 2:40:17] [@jblow-2015-04-24-auto-cast, 1:20:19]

## Pointer and array casts

Converting a pointer to an array type yields an array stored on the stack, and writes to it do not reach the memory the pointer refers to. The compiler accepts a cast from a pointer to an array, although its result can be wrong. [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 0:44:38] [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 0:08:57]

A pointer cast changes the type the compiler associates with a memory address. Casting a float pointer so that it refers to a `uint32` leaves the stored value unchanged, and the bits at that address are then read as a `uint32`. [@steven-mccauley-2026-11-22-learning-jai-programming-episode-5, 1:04:41] [@tsoding-daily-2023-02-22-i-thought-this-was-impossible-without, 0:22:11]

An integer may be cast to a pointer. Casting a constant pointer to an integer currently produces a constant, which is not the intended behaviour. A relative pointer converted to its underlying integer type produces the integer held inside it. [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 6:24:56] [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:39:24] [@jblow-stream-2022-01-10-delivering-value-people, 1:31:08]

## Bool and any casts

A cast of an array to `bool` is resolved during compilation when the array is known at that time. An empty array casts to `false`, and a nonempty array casts to `true`. Passing an array to a parameter of type `bool` is not an implicit cast, and it is a compile-time error. [@jblow-2018-02-13-demo-arguments-after-varargs-array-bool, 0:08:22] [@jblow-2018-02-13-demo-arguments-after-varargs-array-bool, 0:07:08] [@jblow-2018-02-13-demo-arguments-after-varargs-array-bool, 0:07:18]

A value converted to `any` has its type information kept in the `any`. When a Variant is cast to `any`, the result holds the Variant's own type information rather than the type information of its base type. [@jblow-stream-2019-01-29-compiler-programming-splitting-atom-table-remove, 3:45:36] [@jblow-stream-2021-12-19-delivering-value-people-short-stream, 0:57:19]
