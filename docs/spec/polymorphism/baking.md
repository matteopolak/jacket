# Baking arguments

`#bake_arguments`, `#bake_constants` and baked constants.

## Argument baking

Applying `#bake_arguments` to a call yields a procedure in which the specified arguments are fixed, so it takes fewer arguments than the original. This is essentially currying. The declaration below sets `x` to 33 in `proc`.[1][2][3][4][5]

```jai
proc2 :: #bake_arguments proc(x = 33);
```

### Named arguments

Named arguments may be passed to `#bake_arguments` when it bakes a polymorphic procedure, and they may be written in any order, as in a regular procedure call. The declaration below passes `N` and `T` by name.[6][7]

```jai
bar := #bake_arguments foo(N = 4, T = float);
```

## Value baking

A value bake gives a value to a named parameter, and the caller of the resulting procedure no longer supplies it. Parameters that are not named stay parameters. The declaration below gives the `b` parameter of `multiplier` the value `-9`.[8][9][10][11]

```jai
muller :: #bake_arguments multiplier(b = -9);
```

## Polymorphic baking

A bake can also give values to polymorphic variables, some or all of them, and `#procedure_of_call` resolves the ones left over. When all of them are fixed, the result is a compiled, non-polymorphic procedure.[12][13][14]

## Compile-time behaviour

Baking happens at compile time. The baked procedure is a separately compiled specialization that does not call the procedure it was made from, and it is not generated while the program runs.[15][16][17][18]

No closure is created, and a debugger can step through a baked procedure.[19][20][21]

## Baking structs

Argument baking applies to structs. `#bake_constants` may partly bake a struct, and the parameters left over are provided afterwards. Giving a struct its arguments, to obtain its baked-down form, is done wholly at compile time, and those arguments must be constant.[22][23][24][25]

## Errors and constraints

Arguments given to `#bake_arguments` have to be constants, an expression that evaluates to a constant qualifies, and a non-constant argument is rejected with an error. Applying a bake to something that is neither a procedure nor a struct is an error. A baked procedure takes arguments whose types agree with those fixed at bake time, and an argument of a non-matching type is an error.[26][27][28][29]

The compiler checks named value-bake arguments during type checking, and a mismatch between an argument's type and its parameter's type is reported at that argument. The declaration below passes a string to the `b` parameter, which has type `float`.[30][31]

```jai
multiplier :: (a: float, b: float) -> float { return a * b; }
muller :: #bake_arguments multiplier(b = "hello");
```

[1]: @jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party 5:02:35
[2]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 2:56:53
[3]: @jblow-2018-05-29-wrong-turn-part-2 1:29:18
[4]: @jblow-stream-2019-01-29-big-structural-change-again-compiler-uh 1:40:54
[5]: @jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep 2:21:26
[6]: @jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party 4:57:25
[7]: @jblow-2015-04-01-polymorphic-procedures-part-1 0:40:22
[8]: @jblow-stream-2019-01-29-compiler-debugging-simplification-programming 1:54:34
[9]: @jblow-stream-2019-01-29-compiler-debugging-simplification-programming 1:27:46
[10]: @jblow-2015-04-02-polymorphic-procedures-part-2 0:48:18
[11]: @jblow-stream-2019-01-29-compiler-programming-more-polymorphism-cleanup 1:42:21
[12]: @jblow-stream-2019-01-29-robustness-weird-polymorphism-cases 0:55:43
[13]: @jblow-stream-2019-01-29-compiler-demo-small-features-improvements 1:32:27
[14]: @jblow-2015-04-01-polymorphic-procedures-part-1 0:36:10
[15]: @jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep 2:38:34
[16]: @jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery 1:21:09
[17]: @jblow-2015-04-01-polymorphic-procedures-part-1 0:36:15
[18]: @jblow-2018-06-06-q-after-compiler-demo-small-features 0:01:46
[19]: @jblow-2015-04-02-polymorphic-procedures-part-2 0:48:57
[20]: @jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery 1:18:47
[21]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 2:57:17
[22]: @jblow-stream-2021-03-22-compiler-fixins 5:01:29
[23]: @kevin-finn-2021-08-02-experimenting-before-after-hooks-writing-specs 0:44:20
[24]: @jblow-stream-2021-12-10-documenting-continued 0:46:36
[25]: @jblow-stream-2021-12-10-documenting-continued 0:26:23
[26]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 0:47:46
[27]: @jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party 4:58:37
[28]: @jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery 1:30:42
[29]: @jblow-2015-04-01-polymorphic-procedures-part-1 0:36:49
[30]: @jblow-stream-2019-01-29-compiler-debugging-simplification-programming 1:32:17
[31]: @jblow-stream-2021-12-19-delivering-value-people-short-stream 0:57:19
