# Baking arguments

`#bake_arguments`, `#bake_values` and baked constants.

## Compile-time evaluation

Calling a procedure with a constant argument for `y` under `#bake` makes the compiler specialize that procedure. [@jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep, 2:38:34]

`bake` runs at compile time, and the procedure it produces is compiled ahead of time rather than generated while the program runs. [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 1:21:09] [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:36:15]

A procedure produced by `bake` is not placed in the current stack frame. [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 1:18:47]

A bake compiles to an optimized procedure that a debugger can step through. [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 2:57:17]

A value baked into a procedure yields a newly compiled copy of that procedure at compile time, and no closure is created. [@jblow-2015-04-02-polymorphic-procedures-part-2, 0:48:57]

A baked procedure is separately compiled and does not call the procedure it was made from. [@jblow-2018-06-06-q-after-compiler-demo-small-features, 0:01:46]

## Argument baking

Applying `#bake_arguments` to a call yields a procedure in which the specified compile-time arguments are fixed. [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 5:02:35] [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 2:56:53]

The declaration below sets `x` to 33 in `proc`. [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 5:02:35]

```jai
proc2 := #bake_arguments proc(x = 33);
```

Argument baking can produce a procedure that takes fewer arguments than the original, which is essentially currying, and it can reduce one procedure to another with some of its arguments substituted, yielding simpler procedures. [@jblow-2018-05-29-wrong-turn-part-2, 1:29:18] [@jblow-stream-2019-01-29-big-structural-change-again-compiler-uh, 1:40:54] [@jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep, 2:21:26]

Named arguments may be passed to `#bake_arguments` when it bakes a polymorphic procedure, and they may be written in any order, as in a regular procedure call. [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 4:57:25] [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:40:22]

The declaration below passes `N` and `T` by name. [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 4:57:25]

```jai
bar := #bake_arguments foo(N = 4, T = float);
```

## Value baking

A named argument may be supplied to `#bake_values` for a parameter of the procedure being baked. [@jblow-stream-2019-01-29-compiler-debugging-simplification-programming, 1:54:34]

The declaration below gives the `b` parameter of `multiplier` the value `-9`. [@jblow-stream-2019-01-29-compiler-debugging-simplification-programming, 1:54:34]

```jai
muller :: #bake_values multiplier(b = -9);
```

Arguments to a value bake can each be omitted. [@jblow-stream-2019-01-29-compiler-debugging-simplification-programming, 1:27:46]

A `#bake_values` directive yields a procedure in which a specified argument is pre-applied, so the caller no longer supplies a baked value when the procedure is called. [@jblow-2015-04-02-polymorphic-procedures-part-2, 0:48:18] [@jblow-stream-2019-01-29-compiler-programming-more-polymorphism-cleanup, 1:42:21]

## Polymorphic baking

A bake yields a procedure by giving values to type parameters. [@jblow-stream-2019-01-29-robustness-weird-polymorphism-cases, 0:55:43]

Polymorphic variables can be baked selectively, and `procedure of call` supplies whichever remain. [@jblow-stream-2019-01-29-compiler-demo-small-features-improvements, 1:32:27]

The `bake` directive yields a procedure that is compiled and non-polymorphic, since its polymorphic type variables are fixed during compilation. [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:36:10]

A bake call can omit some arguments, and that complicates overload resolution. [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 2:17:54]

Calling a polymorphic procedure that has value bakes may polymorph that procedure twice. [@jblow-2017-06-27-polymorphism-cleanup-5, 0:01:33]

A lambda's baked values are recorded in its types scope. [@jblow-2017-06-26-compiler-programming-polymorphism-cleanup-1, 2:25:51]

A source lambda of a polymorphic procedure may carry an `auto-value bake`. [@jblow-stream-2019-01-29-compiler-programming-more-polymorphism-cleanup, 1:39:24]

## Structs

Argument baking applies to structs, and a struct literal is baked by default. [@jblow-stream-2021-03-22-compiler-fixins, 5:01:29] [@kevin-finn-2021-08-02-experimenting-before-after-hooks-writing-specs, 0:44:20]

A bake directive may partly bake a struct, and the parameters left over are provided afterwards. [@jblow-stream-2021-12-10-documenting-continued, 0:46:36]

Giving a struct its arguments, to obtain its baked-down form, is done wholly at compile time, and those arguments must be constant. [@jblow-stream-2021-12-10-documenting-continued, 0:26:23]

## Constraints and errors

Arguments given to `bake` have to be constants, an expression that evaluates to a constant qualifies, and a non-constant argument is rejected with an error. [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 0:47:46] [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 4:58:37]

Applying a bake to something that is not a procedure produces a user-facing error. [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 1:30:42]

A baked procedure takes arguments whose types agree with those fixed at bake time, and an argument of a non-matching type is an error. [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:36:49]

The compiler checks named value-bake arguments during type checking, and a mismatch between an argument's type and its parameter's type is reported at that argument. [@jblow-stream-2019-01-29-compiler-debugging-simplification-programming, 1:32:17]

The declaration below passes a string to the `b` parameter, which has type `float`. [@jblow-stream-2019-01-29-compiler-debugging-simplification-programming, 1:32:17]

```jai
multiplier :: (a: float, b: float) -> float { return a * b; }
muller :: #bake_values multiplier(b = "hello")
```

The compiler also detects type mismatches that involve auto-bakes. [@jblow-stream-2021-12-19-delivering-value-people-short-stream, 0:57:19]
