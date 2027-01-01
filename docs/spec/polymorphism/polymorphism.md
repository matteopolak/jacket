# Polymorphic procedures

Polymorphic procedures: `$` parameters, polymorphic types and values, return types.

## Declaration

### Polymorphic parameters

A `$` before a type name in a parameter's type declares a type variable, and a `$` before a parameter name makes the parameter compile-time. An array parameter may be written `[]$T`. The declaration below has such an array parameter together with an `$equal` parameter whose type refers to `T`.[1][2]

```jai
array_contains :: (array: [] $T, value: T, $equal: (T, T) -> bool) -> bool {
    for array if equal(it, value) return true;
    return false;
}
```

### Constants scope and body

The constants block of a polymorphic procedure belongs to that procedure alone. It forms an extra scope placed above the argument, return, and body scopes. Every polymorphic procedure needs a body.[3][4][5][6]

### Return types

A return type can be computed from the parameter types. A constant of the procedure is settled during compilation and can serve as a type in the return list.[7][8]

## Compile-time evaluation

### Detection

The compiler may be unable to tell whether a procedure must be polymorphic until it has type checked the header. Metaprograms can check a polymorphic procedure statically, although the types of the values it contains can be unknown.[9][10][11]

### Binding

Resolution of polymorphism happens during compilation, and the language has no runtime mechanism for it. A polymorphic procedure is lexically scoped. An uninstantiated polymorphic procedure is kept as data in memory rather than compiled into machine code. Polymorphs are semantic objects, not macros.[12][13][14][15][16][17]

### Code generation

A polymorphic procedure produces no code unless a call to it exists. Compilation of it cannot begin until its arguments are supplied, because the argument types determine the code to generate. Directives written inside it take no effect merely from its declaration.[18][19][20]

## Instantiation

### Copying

A call to a polymorphic procedure makes a copy of the procedure, then writes values into the names of its constants block and infers the copy again. The instance is then fixed as a non-polymorphic procedure, which the compiler creates and type-checks. Specialization is performed fully at compile time.[21][22][23][24]

### Syntax tree copies

Instantiation works on a duplicate of the procedure's syntax tree, processing each copy for its own types rather than reparsing the source.[25][26]

### Per-type instances

Each instantiation with a new type causes the whole procedure to be compiled again. Every instance is emitted as its own function, and all instances share one name.[27][28]

### Baking

Baking fixes a parameter inside the procedure and causes recompilation. One argument may be baked while the procedure stays polymorphic for other callers.[29][30]

### Call-dependent versions

How a polymorphic procedure is called determines its type. The call site selects the version a call uses, and whether an argument is a constant can change which version runs.[31][32]

### Identity

A call reuses an existing instance when the types it solves are the same.[33]

## Resolution

### Overloads

Resolving an overload that includes a polymorphic candidate can require solving that candidate's polymorphism as part of resolving the call. Only the candidate that is selected gets compiled.[34][35][36]

### Nested matches

Nested polymorphic matches may need several passes, because a type can depend on types that remain unresolved. Polymorphic expressions may nest to arbitrary depth, and the compiler resolves them when a solution exists.[37][38]

### Solving before use

Polymorphic resolution happens at compile time, so each call must have all of its types determined when it finishes. Every polymorphic variable must be fixed before compiled code may use the procedure.[39][40]

## Restrictions

### Foreign procedures and entry points

Neither a foreign procedure nor the entry point of a program may be polymorphic.[41][42]

### Runtime use

A polymorphic procedure is not legal as a runtime expression. It may not be stored in a runtime variable.[43][44]

### Operators

Binary math operators applied to polymorphic procedures are illegal.[45]

### Exports and metadata

Polymorphic procedures are exported by the compiler. Instantiation preserves the no-context status of a procedure. The argument count of a procedure with varargs is not treated as a polymorphic variable.[46][47][48]

## Errors

### Unresolved calls

An attempt to call a procedure whose polymorphism is unresolved is an error, as is a procedure that remains polymorphic after instantiation. A procedure still polymorphic when compilation ends is reported as an error, because too few parameter definitions were given to make it fully specific. Instantiation that leaves some polymorph variables unsatisfied is also an error.[49][50][51][52]

### Undefined parameters

A call whose result stays polymorphic is meaningless when a needed type parameter is not defined, and it is rejected. The compiler reports a polymorphic variable whose binding is itself a still-polymorphic type. If inference fails for a polymorphic procedure, the compiler undoes the polymorph.[53][54][55]

### Sizes and dimensions

Matching a polymorphic array dimension against an array that is not fixed-size is an error. A polymorphic procedure may accept arguments of unequal numeric sizes if the smaller one converts into the other's type, and an argument that does not convert is a type error.[56][57]

[1]: @jblow-stream-2020-01-08-morning-movement-debugging 0:13:55
[2]: @jblow-stream-2022-07-28-pressing-keys-computer-keyboard-uywec9la0 0:28:37
[3]: @jblow-stream-2019-01-29-big-structural-change-again-compiler-uh 0:12:44
[4]: @jblow-stream-2021-11-30-documentapalooza-day-2 2:56:27
[5]: @jblow-stream-2019-09-04-compiler-cleanup-patrol 2:58:28
[6]: @jblow-stream-2019-09-04-compiler-cleanup-patrol 0:56:34
[7]: @reddit-2020-04-25-syntax-fokwat4
[8]: @jblow-stream-2021-11-30-documentapalooza-day-2 3:05:05
[9]: @jblow-2017-07-28-checking-print-calls 0:37:34
[10]: @jblow-stream-2019-01-29-late-night-compiler-crash-fixes 0:15:30
[11]: @jblow-stream-2019-01-29-late-night-compiler-programming-chill-style 0:38:52
[12]: @jblow-clips-2024-07-25-jonathan-blow-design-jai 0:11:41
[13]: @jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking 3:09:34
[14]: @jblow-2017-06-27-compiler-programming-polymorphism-cleanup-3 3:04:10
[15]: @jblow-2018-05-29-wrong-turn-part-1 0:04:45
[16]: @jblow-stream-2020-07-23-compiler-working-small-stuff 1:11:14
[17]: @jblow-stream-2023-07-04-compiler-plus-ice-cream 0:41:48
[18]: @jblow-stream-2021-11-30-documentapalooza-day-2 2:17:54
[19]: @jblow-stream-2021-11-30-documentapalooza-day-2 2:13:05
[20]: @jblow-stream-2021-11-30-documentapalooza-day-2 2:17:42
[21]: @jblow-stream-2020-01-08-programming-compiler-stuff 3:15:17
[22]: @jblow-stream-2019-01-29-game-engine-programming-compile-time-checks-bhgbcjiaq8 0:39:22
[23]: @jblow-stream-2019-01-11-compiler-programming-polymorphism-cleanup 0:15:54
[24]: @jblow-stream-2020-01-08-evening-movement-debugging 1:13:11
[25]: @jblow-2016-09-29-q-llvm-back-end-speed-overview 0:18:32
[26]: @jblow-stream-2019-09-04-compiler-restructuration 0:27:52
[27]: @jblow-stream-2019-01-29-demo-implicit-polymorphism-stronger-type-info 0:32:26
[28]: @jblow-stream-2023-07-14-treemap-viewer-part-7-last 0:10:34
[29]: @jblow-stream-2019-01-29-compiler-debugging-simplification-programming 1:09:01
[30]: @jblow-2018-05-29-wrong-turn-part-1 0:26:57
[31]: @jblow-stream-2021-11-30-documentapalooza-day-2 0:20:23
[32]: @jblow-stream-2021-12-10-documenting-continued 0:17:04
[33]: @jblow-2017-06-26-compiler-programming-polymorphism-cleanup-1 1:26:20
[34]: @jblow-stream-2021-03-21-compiler-programming-polymorphisthmus 1:56:42
[35]: @jblow-stream-2019-01-29-compiler-debugging-simplification-involving 0:24:31
[36]: @jblow-stream-2020-12-03-programming 0:31:40
[37]: @jblow-stream-2019-01-29-compiler-profilin 0:23:20
[38]: @jblow-2018-05-29-wrong-turn-part-2 1:18:38
[39]: @jblow-stream-2019-01-29-compiler-bug-fixin 2:46:17
[40]: @jblow-stream-2021-07-30-harvey-dent-can-we-trust-him-envti7swcmu 2:05:30
[41]: @jblow-2018-02-09-better-procedure-calls-1 0:28:13
[42]: @jblow-2017-01-25-livestream-compiler-refactoring-cleanup 1:27:43
[43]: @jblow-stream-2021-10-26-compiler-night 0:16:25
[44]: @jblow-stream-2021-12-10-documenting-continued 2:56:46
[45]: @jblow-stream-2023-08-21-compiler-x9vuzatca5c 0:13:05
[46]: @jblow-stream-2019-01-29-big-compiler-refactor 1:14:49
[47]: @jblow-stream-2022-03-15-delivering-value-people 1:19:15
[48]: @jblow-2016-05-23-discussion-iteration 0:20:55
[49]: @jblow-stream-2019-09-04-compiler-bug-divestment-program 0:33:00
[50]: @jblow-2018-02-05-compiler-debugging-february-3 1:51:46
[51]: @jblow-stream-2021-03-21-morning-compiler-programming 1:46:11
[52]: @jblow-2017-06-26-compiler-programming-polymorphism-cleanup-1 1:39:53
[53]: @jblow-stream-2021-03-21-morning-compiler-programming 1:03:05
[54]: @jblow-stream-2021-03-21-morning-compiler-programming 2:00:31
[55]: @jblow-2018-05-27-compiler-debugging-autopoly-fix 0:36:42
[56]: @jblow-stream-2022-01-12-dangerous-nights-crew 1:21:08
[57]: @jblow-2019-04-07-compiler-programming-implementing-16-intrinsics 2:30:50
