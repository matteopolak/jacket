# Polymorphic procedures

A polymorphic procedure leaves some of its types or compile-time values open, and each call fills them in.

[Polymorph variables](polymorphic-types.md), [`$` parameters](polymorphic-parameters.md), [polymorphic structs](polymorphic-structs.md), [how calls are matched and instances shared](polymorph-solving.md), [`#modify`](modify.md) and [baking](baking.md) have their own pages.

## Compile-time polymorphism

Jai supports compile-time polymorphism, and polymorphism and generics rest on overload resolution and are tightly bound up with it.[1][2][3]

Resolution of polymorphism happens during compilation, and the language has no runtime mechanism for it. A polymorphic procedure is lexically scoped. One that has not been instantiated is kept as data in memory rather than compiled into machine code, and it gets no bytecode. Polymorphs are semantic objects, not macros.[4][5][6][7][8][9][10][11]

## Declaration

### Polymorphic parameters

A `$` before a type name in a parameter's type declares a type variable, and a `$` before a parameter name makes the parameter compile-time. An array parameter may be written `[]$T`. Here an array parameter appears together with an `$equal` parameter whose type refers to `T`.[12][13]

```jai
array_contains :: (array: [] $T, value: T, $equal: (T, T) -> bool) -> bool {
    for array if equal(it, value) return true;
    return false;
}
```

### Determining polymorphism

A procedure is polymorphic when one of its arguments is polymorphic, either because it is written with `$` or because its type is a polymorphic struct whose parameters are left unfilled. The second case cannot be told from the syntax alone.[14][15] The compiler may be unable to tell whether a procedure must be polymorphic until it has type checked the header. Metaprograms can check a polymorphic procedure statically, although the types of the values it contains can be unknown.[16][17][18]

### Type parameters

Within a polymorphic procedure, `$T` may stand for the type of parameters and of the result. A procedure parameter may be declared as `$T`, and an `#assert` can narrow `T` to a chosen set of types.[19][20][21]

```jai
slider :: (_r: Rect, value: *$T, min: T, max: T, theme: *Slider_Theme, prefix := "", suffix := "", identifier: s64 = 0, loc := #caller_location) -> bool {
    #assert (T == float) || (T == float64) || (T == int);
    // ...
}
```

### Constants scope and body

The constants block of a polymorphic procedure belongs to that procedure alone. It forms an extra scope placed above the argument, return and body scopes. Every polymorphic procedure needs a body.[22][23][24][25]

### Return types

A return type can be computed from the parameter types, and a constant of the procedure, which is settled during compilation, can serve as a type in the return list.[26][27]

## Code generation

A polymorphic procedure produces no code unless a call to it exists. Compilation of it cannot begin until its arguments are supplied, because the argument types determine the code to generate, and directives written inside it take no effect merely from its declaration.[28][29][30] A type cannot be decided at compile time from a value that is only available at run time.[10][11] The compiler exports polymorphic procedures.[31][32][33]

## Passing polymorphic procedures

A polymorphic procedure can be supplied as an argument to another procedure when the call makes every type determinable. One passed to a non-polymorphic procedure is specialized at that point, and its type parameter is settled then.[34][35][36]

A polymorphic procedure and a non-polymorphic one can stand in for each other. Constants can be folded into a more general signature at compile time, which gives a fully compile-time form of currying.[37][38]

## Resolution

Resolving an overload that includes a polymorphic candidate can require solving that candidate's polymorphism as part of resolving the call, and only the selected candidate gets compiled.[39][40][41]

Nested polymorphic matches may need several passes, because a type can depend on types that remain unresolved. Polymorphic expressions may nest to arbitrary depth, and the compiler resolves them when a solution exists.[42][43]

Polymorphic resolution happens at compile time, so each call must have all of its types determined when it finishes, and every polymorphic variable must be fixed before compiled code may use the procedure.[44][45] The argument count of a procedure with varargs is not treated as a polymorphic variable.[31][32][33]

## Restrictions

Neither a foreign procedure nor the entry point of a program may be polymorphic.[46][47] A polymorphic procedure is not legal as a runtime expression and may not be stored in a runtime variable.[48][49] Binary math operators applied to polymorphic procedures are illegal.[50]

## Errors

### Unresolved calls

An attempt to call a procedure whose polymorphism is unresolved is an error, as is a procedure that remains polymorphic after instantiation. A procedure still polymorphic when compilation ends is reported as an error, because too few parameter definitions were given to make it fully specific. Instantiation that leaves some polymorph variables unsatisfied is also an error.[51][52][53][54]

### Undefined parameters

A call whose result stays polymorphic is meaningless when a needed type parameter is not defined, and it is rejected. The compiler reports a polymorphic variable whose binding is itself a still-polymorphic type, and if inference fails for a polymorphic procedure, it undoes the polymorph.[55][56][57]

### Sizes and dimensions

Matching a polymorphic array dimension against an array that is not fixed-size is an error. A polymorphic procedure may accept arguments of unequal numeric sizes if the smaller one converts into the other's type, and an argument that does not convert is a type error.[58][59]

[1]: @writing-my-first-2026-11-18-learning-jai-programming-episode-1 0:19:10
[2]: @jblow-2016-05-21-demo-iterators-overloading-x-polymorphism 0:56:10
[3]: @lambdaconf-2024-06-13-interview-jonathan-blow-lambdaconf-2024 0:12:42
[4]: @jblow-clips-2024-07-25-jonathan-blow-design-jai 0:11:41
[5]: @jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking 3:09:34
[6]: @jblow-2017-06-27-compiler-programming-polymorphism-cleanup-3 3:04:10
[7]: @jblow-2018-05-29-wrong-turn-part-1 0:04:45
[8]: @jblow-stream-2020-07-23-compiler-working-small-stuff 1:11:14
[9]: @jblow-stream-2023-07-04-compiler-plus-ice-cream 0:41:48
[10]: @jblow-2019-10-31-livestream-metaprogramming-use-case-command-line-twqxtf7vfzk 1:29:55
[11]: @jblow-stream-2019-09-04-compiler-cleanup-patrol 2:03:10
[12]: @jblow-stream-2020-01-08-morning-movement-debugging 0:13:55
[13]: @jblow-stream-2022-07-28-pressing-keys-computer-keyboard-uywec9la0 0:28:37
[14]: @jblow-2018-05-29-robustness-advanced-polymorphism-cases 1:15:10
[15]: @jblow-stream-2019-01-29-big-structural-change-again-compiler-uh 0:31:08
[16]: @jblow-2017-07-28-checking-print-calls 0:37:34
[17]: @jblow-stream-2019-01-29-late-night-compiler-crash-fixes 0:15:30
[18]: @jblow-stream-2019-01-29-late-night-compiler-programming-chill-style 0:38:52
[19]: @jblow-2014-11-12-namespaces-using-part-1 1:12:50
[20]: @nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language 0:27:36
[21]: @jblow-stream-2021-07-31-harvey-dent-can-we-trust-him 2:55:06
[22]: @jblow-stream-2019-01-29-big-structural-change-again-compiler-uh 0:12:44
[23]: @jblow-stream-2021-11-30-documentapalooza-day-2 2:56:27
[24]: @jblow-stream-2019-09-04-compiler-cleanup-patrol 2:58:28
[25]: @jblow-stream-2019-09-04-compiler-cleanup-patrol 0:56:34
[26]: @reddit-2020-04-25-syntax-fokwat4
[27]: @jblow-stream-2021-11-30-documentapalooza-day-2 3:05:05
[28]: @jblow-stream-2021-11-30-documentapalooza-day-2 2:17:54
[29]: @jblow-stream-2021-11-30-documentapalooza-day-2 2:13:05
[30]: @jblow-stream-2021-11-30-documentapalooza-day-2 2:17:42
[31]: @jblow-stream-2019-01-29-big-compiler-refactor 1:14:49
[32]: @jblow-stream-2022-03-15-delivering-value-people 1:19:15
[33]: @jblow-2016-05-23-discussion-iteration 0:20:55
[34]: @jblow-stream-2019-01-29-compiler-bug-fixin 2:46:25
[35]: @jblow-stream-2019-01-29-big-structural-change-again-compiler-uh 0:33:00
[36]: @jblow-2016-09-01-demo-quick-lambdas-looping-polymorph-solver 0:11:17
[37]: @lambdaconf-2024-06-13-interview-jonathan-blow-lambdaconf-2024 0:13:25
[38]: @lambdaconf-2024-06-13-interview-jonathan-blow-lambdaconf-2024 0:13:16
[39]: @jblow-stream-2021-03-21-compiler-programming-polymorphisthmus 1:56:42
[40]: @jblow-stream-2019-01-29-compiler-debugging-simplification-involving 0:24:31
[41]: @jblow-stream-2020-12-03-programming 0:31:40
[42]: @jblow-stream-2019-01-29-compiler-profilin 0:23:20
[43]: @jblow-2018-05-29-wrong-turn-part-2 1:18:38
[44]: @jblow-stream-2019-01-29-compiler-bug-fixin 2:46:17
[45]: @jblow-stream-2021-07-30-harvey-dent-can-we-trust-him-envti7swcmu 2:05:30
[46]: @jblow-2018-02-09-better-procedure-calls-1 0:28:13
[47]: @jblow-2017-01-25-livestream-compiler-refactoring-cleanup 1:27:43
[48]: @jblow-stream-2021-10-26-compiler-night 0:16:25
[49]: @jblow-stream-2021-12-10-documenting-continued 2:56:46
[50]: @jblow-stream-2023-08-21-compiler-x9vuzatca5c 0:13:05
[51]: @jblow-stream-2019-09-04-compiler-bug-divestment-program 0:33:00
[52]: @jblow-2018-02-05-compiler-debugging-february-3 1:51:46
[53]: @jblow-stream-2021-03-21-morning-compiler-programming 1:46:11
[54]: @jblow-2017-06-26-compiler-programming-polymorphism-cleanup-1 1:39:53
[55]: @jblow-stream-2021-03-21-morning-compiler-programming 1:03:05
[56]: @jblow-stream-2021-03-21-morning-compiler-programming 2:00:31
[57]: @jblow-2018-05-27-compiler-debugging-autopoly-fix 0:36:42
[58]: @jblow-stream-2022-01-12-dangerous-nights-crew 1:21:08
[59]: @jblow-2019-04-07-compiler-programming-implementing-16-intrinsics 2:30:50
