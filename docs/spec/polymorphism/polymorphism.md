# Polymorphic procedures

Polymorphic procedures: `$` parameters, polymorphic types and values, return types.

## Declaration

### Polymorphic parameters

A `$` placed before a parameter name declares a polymorphic type parameter. An array parameter may be written `[]$T`. The declaration below has such an array parameter together with a `$func` parameter whose type refers to `T`.[1][2]

```jai
array_contains :: inline (array: []$T, user_var: $12, $func: (*T, T2) ) ()
```

### Constants scope and body

The constants block of a polymorphic procedure belongs to that procedure alone. It forms an extra scope placed above the argument, return, and body scopes. Every polymorphic procedure needs a body, and the compiler type-checks each one to confirm that it is present.[3][4][5][6]

### Return types

A trailing return type computes the return type from the parameter types. A type parameter introduced with `::` in the constants block is settled during compilation and can serve as a type inside the returns block.[7][8]

## Compile-time evaluation

### Detection

The compiler can determine a procedure's polymorphic status, but until the header is type-checked it may be unable to tell whether the procedure must be polymorphic. Metaprograms run at compile time can check a polymorphic procedure statically, although the types of the values it contains can be unknown.[9][10][11]

### Binding

Resolution of polymorphism happens during compilation, and the language has no runtime mechanism for it. A polymorphic procedure is lexically scoped, bound at compile time, and not generated at runtime. An uninstantiated polymorphic procedure is kept as data in memory rather than compiled into machine code. Polymorphs are semantic objects, not macros.[12][13][14][15][16][17]

### Code generation

A polymorphic procedure produces no code unless a call to it exists. Compilation of it cannot begin until its arguments are supplied, because the argument types determine the code to generate. Directives written inside it take no effect merely from its declaration.[18][19][20]

## Instantiation

### Copying

A call to a polymorphic procedure makes a copy of the procedure, or of the portion of it that matters, then writes values into the names of its constants block and infers the copy again. The instance is then fixed as a non-polymorphic procedure, which the compiler creates and type-checks. Specialization is performed fully at compile time.[21][22][23][24]

### Syntax tree copies

Instantiation works on a duplicate of the procedure's syntax tree, processing each copy for its own types rather than reparsing the source. Expressions whose resolution may differ under polymorphism are copied separately for each instance, because the name they use can resolve to a different symbol for each type.[25][26][27][28]

### Per-type instances

Each instantiation with a new type causes the whole procedure to be compiled again. Every instance is emitted as its own function, and all instances share one name. Each instance needs its own distinct set of arguments, and two instances of one procedure may have distinct types.[29][30][31][32]

### Matching

Matching types against a polymorphic procedure fixes its polymorphic variables, which are taken from those types. An instance is specialized for the types its call sites need. A type that has to be available while compiling is hard-coded into a generated version of the procedure.[33][34][35]

### Baking

Baking fixes a parameter inside the procedure and causes recompilation. One argument may be baked while the procedure stays polymorphic for other callers. Baking and call-time polymorphism are handled in a single phase.[36][37][38]

### Call-dependent versions

How a polymorphic procedure is called determines its type. A parameter may take an adaptable type in place of a concrete one. The call site selects the version a call uses, and whether an argument is a constant can change which version runs. Separate versions share no code at the level of machine instructions.[39][40][41][42]

### Identity

An instance is identified with an existing instance when their type blocks match. The type blocks of one procedure's instances have the same number of entries, in the same order, and corresponding slots carry matching names.[43][44]

## Resolution

### Overloads

Until an overload selects a polymorphic procedure as the closer match, the compiler holds it as a proposal, and the selected candidate alone is compiled. Resolving an overload that includes a polymorphic candidate takes extra checking. Checking an overload can require solving the procedure's polymorphism as part of resolving the call.[45][46][47]

### Nested matches

Nested polymorphic matches may need several passes, because a type can depend on types that remain unresolved. Polymorphic expressions may nest to arbitrary depth, and the compiler is intended to resolve them whenever a solution exists.[48][49]

### Solving before use

Polymorphic resolution happens at compile time, so each call must have all of its types determined when it finishes. Every polymorphic variable must be fixed before compiled code may use the procedure. Polymorph resolution assigns the type variables, yet it never verifies afterward that the instances agree.[50][51][52]

### Unknown types

A polymorphic expression is given a special type that marks its type as unknown. That marking moves upward until it reaches the procedure's outermost level.[53]

## Restrictions

### Foreign procedures and entry points

Neither a foreign procedure nor the entry point of a program may be polymorphic. Preload code cannot use polymorphism, since that code depends on data structures not yet compiled.[54][55][56]

### Runtime use

A polymorphic procedure is not legal as a runtime expression. It may not be stored in a runtime variable.[57][58]

### Operators and types

Binary math operators applied to polymorphic procedures are illegal. Declaring a polymorphic procedure type is forbidden.[59][60]

### Exports and metadata

Polymorphic procedures are exported by the compiler. Instantiation preserves the no-context status of a procedure. The argument count of a `VerArgs` procedure is not treated as a polymorphic variable.[61][62][63]

### Polymorphic variables

A polymorphic procedure works when its polymorphic variable sits at the top level. It does not work when that variable is inside another procedure.[64]

## Errors

### Unresolved calls

An attempt to call a procedure whose polymorphism is unresolved is an error, as is a procedure that remains polymorphic after instantiation. A procedure still polymorphic when compilation ends is reported as an error, because too few parameter definitions were given to make it fully specific. Instantiation that leaves some polymorph variables unsatisfied is also an error.[65][66][67][68]

### Undefined parameters

A call whose result stays polymorphic is meaningless when a needed type parameter is not defined, and it is rejected. The compiler reports a polymorphic variable whose binding is itself a still-polymorphic type. If inference fails for a polymorphic procedure, the compiler undoes the polymorph.[69][70][71]

### Sizes and dimensions

Matching a polymorphic array dimension against an array that is not fixed-size is reported by the compiler. A polymorphic procedure may accept arguments of unequal numeric sizes if the smaller one converts into the other's type, and an oversized value yields a type-check error.[72][73]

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
[27]: @jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature 3:10:27
[28]: @jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature 3:10:15
[29]: @jblow-stream-2019-01-29-demo-implicit-polymorphism-stronger-type-info 0:32:26
[30]: @jblow-stream-2023-07-14-treemap-viewer-part-7-last 0:10:34
[31]: @jblow-stream-2021-11-22-if-jackass 1:18:58
[32]: @jblow-stream-2025-02-26-delivering-value-people 2:02:35
[33]: @jblow-2017-02-04-livestream-compiler-debugging 0:07:33
[34]: @jblow-stream-2019-01-29-game-engine-programming-sound-hud 1:03:21
[35]: @jblow-stream-2019-01-29-new-years-streamve-compiler-programming 2:23:42
[36]: @jblow-stream-2019-01-29-compiler-debugging-simplification-programming 1:09:01
[37]: @jblow-2018-05-29-wrong-turn-part-1 0:26:57
[38]: @jblow-stream-2019-01-29-compiler-programming-more-polymorphism-cleanup 1:47:13
[39]: @jblow-stream-2021-11-30-documentapalooza-day-2 0:20:23
[40]: @jblow-stream-2021-11-30-documentapalooza-day-2 0:37:11
[41]: @jblow-stream-2021-12-10-documenting-continued 0:17:04
[42]: @jblow-stream-2021-12-10-documenting-continued 0:17:20
[43]: @jblow-2017-06-26-compiler-programming-polymorphism-cleanup-1 1:26:20
[44]: @jblow-stream-2019-01-29-compiler-programming-polymorphism-cleanup 1:35:02
[45]: @jblow-stream-2021-03-21-compiler-programming-polymorphisthmus 1:56:42
[46]: @jblow-stream-2019-01-29-compiler-debugging-simplification-involving 0:24:31
[47]: @jblow-stream-2020-12-03-programming 0:31:40
[48]: @jblow-stream-2019-01-29-compiler-profilin 0:23:20
[49]: @jblow-2018-05-29-wrong-turn-part-2 1:18:38
[50]: @jblow-stream-2019-01-29-compiler-bug-fixin 2:46:17
[51]: @jblow-stream-2021-07-30-harvey-dent-can-we-trust-him-envti7swcmu 2:05:30
[52]: @jblow-stream-2021-06-21-morning-bugsnax 1:31:22
[53]: @jblow-stream-2019-01-11-compiler-programming-polymorphism-cleanup 0:20:00
[54]: @jblow-2018-02-09-better-procedure-calls-1 0:28:13
[55]: @jblow-2017-01-25-livestream-compiler-refactoring-cleanup 1:27:43
[56]: @jblow-stream-2020-12-03-las-vegas-hotel-room-compiler-programming 0:10:32
[57]: @jblow-stream-2021-10-26-compiler-night 0:16:25
[58]: @jblow-stream-2021-12-10-documenting-continued 2:56:46
[59]: @jblow-stream-2023-08-21-compiler-x9vuzatca5c 0:13:05
[60]: @jblow-stream-2019-01-29-big-structural-change-again-compiler-uh 2:05:50
[61]: @jblow-stream-2019-01-29-big-compiler-refactor 1:14:49
[62]: @jblow-stream-2022-03-15-delivering-value-people 1:19:15
[63]: @jblow-2016-05-23-discussion-iteration 0:20:55
[64]: @jblow-2018-05-29-wrong-turn-part-2 0:00:38
[65]: @jblow-stream-2019-09-04-compiler-bug-divestment-program 0:33:00
[66]: @jblow-2018-02-05-compiler-debugging-february-3 1:51:46
[67]: @jblow-stream-2021-03-21-morning-compiler-programming 1:46:11
[68]: @jblow-2017-06-26-compiler-programming-polymorphism-cleanup-1 1:39:53
[69]: @jblow-stream-2021-03-21-morning-compiler-programming 1:03:05
[70]: @jblow-stream-2021-03-21-morning-compiler-programming 2:00:31
[71]: @jblow-2018-05-27-compiler-debugging-autopoly-fix 0:36:42
[72]: @jblow-stream-2022-01-12-dangerous-nights-crew 1:21:08
[73]: @jblow-2019-04-07-compiler-programming-implementing-16-intrinsics 2:30:50
