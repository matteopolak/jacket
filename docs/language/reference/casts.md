# Casts and conversions

Explicit casts, `xx`, implicit conversions and numeric conversions.

## Explicit casts

A cast takes two arguments, the destination type and the expression, and the type may be written inside parentheses following the `cast` keyword. [@reddit-2026-03-13-how-would-you-describe-compare-jais-oa6a9hu] [@jblow-stream-2022-07-31-value-go-brrrrrrr, 1:43:20]

```jai
cast(DestinationType, expression)
```

Casting is special syntax, not an intrinsic procedure. [@jblow-stream-2021-03-21-morning-compiler-programming, 2:53:50]

A cast binds tightly and has high operator precedence. [@jblow-stream-2022-03-14-ui-situation, 1:42:43]

### Cast modifiers

The `no_check` modifier turns off overflow checking for that cast, so an overflowing conversion produces no error. [@jblow-stream-2022-07-31-value-go-brrrrrrr, 1:43:23]

```jai
cast, no_check (Key_Code) #char "D"
```

## Numeric conversions

A cast of a floating-point value to an integer rounds the value toward zero, which for a nonnegative value gives the same result as the floor. [@jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math, 0:52:47] [@jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math, 2:17:01]

A cast to `s64` does not preserve input angles larger than `2**64`. [@jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math, 0:24:31]

On request at compile time, the compiler inserts a runtime check on every numeric cast. [@jblow-stream-2019-09-04-compiler-pro-gramming-important-safety-features, 0:28:41]

## Implicit conversions

A numeric literal or variable converts implicitly to a larger type that can accommodate it. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:29:49]

The language blocks integer conversions into a type that is too small, and blocks converting a signed integer to an unsigned type. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:30:13]

An integer variable is never converted to a float implicitly; the programmer must request a cast. [@jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-2, 2:20:29]

A literal is exempt from the cast that typed variables need. [@jblow-stream-2022-11-01-delivering-value-people, 0:38:03]

Conversions with a runtime cost are not performed automatically, and conversions outside the easy-cast category remain explicit. [@jblow-stream-2019-01-29-compiler-demo, 0:45:09] [@jblow-stream-2019-01-29-super-stream-sunday-launcher-box, 0:30:49]

Type checking may insert an implicit cast in an expression position. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4, 1:13:50]

The compiler checks for array-to-pointer conversions in procedure calls and assignments. [@jblow-stream-2021-03-22-metaprogram-stuff, 0:12:36]

A value converts automatically to a substruct. [@jblow-stream-2019-01-29-new-years-streamve-compiler-programming, 2:12:31]

A numeric constant does not convert implicitly to an integer type alias, in the case examined. [@jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead, 1:53:40]

## Auto casts

The form `xx expression` is an auto cast, and the compiler determines its destination type. [@reddit-2026-03-13-how-would-you-describe-compare-jais-oa6a9hu]

```jai
xx expression
```

An autocast behaves as an explicit cast does, so the compiler needs to understand the conversion. [@jblow-stream-2019-01-29-game-engine-programming-sound-hud, 1:07:18]

An autocast is rejected by the compiler if no conversion is known from the source type to the destination type. [@jblow-2018-07-26-game-engine-programming-sound-hud, 0:59:23]

Autocast works between types that can be cast, but it does not currently work between two struct types passed by value. [@jblow-2017-02-07-compiler-debugging-x64-stuff-implicit-cast, 2:40:17]

## Boolean conversions

An array cast to `bool` gives false when the array is empty and true when it is not. [@jblow-2018-02-13-demo-arguments-after-varargs-array-bool, 0:07:08]

The compiler evaluates an array-to-`bool` cast at compile time if the array is available at compile time. [@jblow-2018-02-13-demo-arguments-after-varargs-array-bool, 0:08:22]

An array-to-`bool` cast does not happen implicitly: passing an array where a procedure expects `bool` is a compile-time error. [@jblow-2018-02-13-demo-arguments-after-varargs-array-bool, 0:07:18]

The `xx` operator converts the integer literals `1` and `0` to `bool`. [@reddit-2024-02-20-can-booleans-be-declared-as-0-krc9zlx]

```jai
foo : bool = xx 1;
bar : bool = xx 0;
```

The `!!` operator converts an integer to `bool`, and a nonzero value becomes true. [@reddit-2024-02-20-can-booleans-be-declared-as-0-krc9zlx]

```jai
foo : bool = !!1;
bar : bool = !!0;
```

## Pointer conversions

A pointer converted to an array type produces a stack copy of the array, so writes through that copy do not reach the memory the pointer addresses. [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 0:44:38]

Casts may name a destination that points to a relative pointer type. [@jblow-stream-2019-09-04-learning-design-patterns-webscale-big-data, 2:19:33]

A relative pointer converted to the integer type used for its storage currently yields the integer held inside the pointer. [@jblow-stream-2022-01-10-delivering-value-people, 1:31:08]

A pointer cast reads a memory address as pointing to another type, and an integer value can be converted into a pointer by a cast. [@steven-mccauley-2026-11-22-learning-jai-programming-episode-5, 1:04:41] [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 6:24:56]

A pointer to `Type_Info` can be cast to `Type_Info_Pointer`. [@valigo-2026-05-19-world-not-ready-jai, 0:44:46]

The compiler treats the result of casting a constant pointer to an integer as constant. [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:39:24]

## Casts to any

A cast to `any` stores type information that the program needs in order to handle the value. [@jblow-stream-2019-01-29-compiler-programming-splitting-atom-table-remove, 3:45:36]

When a Variant is cast to `Any`, the resulting `Any` holds the Variant's own type_info rather than the type_info of its base type. [@jblow-stream-2021-12-16-saturday-night-value-delivery-party, 1:15:01]

## Errors

Setting the same cast modifier flag more than once is an error. [@jblow-stream-2021-05-15-bugsnax-from-mailbag, 0:24:56]

Passing a value of type `Action_Icon` where a `u32` is expected is a type mismatch error. [@jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long, 3:46:02]

An autocast used as a declaration's inferred type is reported as an error at that declaration. [@jblow-2015-04-24-auto-cast, 1:20:19]
