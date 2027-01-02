# How polymorphic calls are matched

The compiler matches each call against the declared parameters, makes an instance for the types it solves, and reuses that instance where it can.

## Matching calls

Each argument of a call to a polymorphic procedure is matched against the shape of its declared parameter, using the ordinary type-matching system. Within a type instantiation, a dollar sign refers to a polymorphic variable.[1][2][3]

Considering a polymorphic overload, the compiler checks whether each of its polymorphic variables admits a match. Polymorphic resolution takes output types into account as well as input values, and an argument supplied to a call may itself be polymorphic.[4][5][6]

## Detection of polymorphic procedures

Whether a procedure is polymorphic can be determined once its header has been parsed, and it is not type checked until it is instantiated.[7][8]

## Stealing polymorphic variables

When a parameter is a procedure type with `$` variables, those variables belong to the outermost enclosing procedure, which solves them. This is called stealing, and it happens after parsing and before type checking.[9][10][11][12]

## Solving and resolution

Types are solved at a call to a polymorphic procedure and at each use of a polymorphic struct.[13][14] Compile-time execution may be needed while a polymorphic type is being resolved, and the compiler then returns to that resolution later. If a polymorphic procedure and a plain one share a name, the compiler decides which candidate is the better fit. The type of an optional argument is resolved along with the other types.[15][16][17]

## Instantiation

### Copying

A call that supplies types to a polymorphic procedure produces an instance: a copy of the procedure with the type values assigned in it, so the original stays unchanged. The type to be inferred is bound within a constants block of the copy before inference runs.[18][19][20] Values are written into the names of the constants block and the copy is inferred again, after which the instance is a fixed non-polymorphic procedure that the compiler creates and type checks. Specialization is performed fully at compile time.[21][22][23][24]

Each instance works on its own duplicate of the procedure's code, processed for its own types without reparsing the source, so the types inside it can be set differently for each one.[25][26][27][28][29][30][31] The copy is made before the compiler checks whether it duplicates an instance already generated, and it is discarded when it does. The new procedure is then compiled like any other.[32][33]

Inference of the copy's type can have to wait when a type it depends on is not yet ready, and if inference fails, the instance is discarded. A polymorphic procedure is not inferred while polymorph variables remain outstanding after its arguments are applied. After specialization, a procedure value has the ordinary procedure type, not a polymorphic one that carries matching variables.[34][35][36][37]

### Fully specialized instances

Each instance is fully specialized, with its type parameters settled, so it does not need the optimizer to match a hand-written non-polymorphic version. Instances are generated from type-checking requirements, so an argument can force an instance for a particular type.[38][39] Instantiation preserves the no-context status of a procedure.[40][41][42]

Each instantiation with a new type compiles the whole procedure again. Every instance is emitted as its own function, and all instances share one name.[43][44]

### Baking

Baking fixes a parameter inside the procedure and causes recompilation. One argument may be baked while the procedure stays polymorphic for other callers.[45][46]

### Call-dependent versions

How a polymorphic procedure is called determines its type. The call site selects the version a call uses, and whether an argument is a constant can change which version runs.[47][48]

## Reuse and deduplication

The compiler compiles a particular polymorphic procedure only once for each combination of type variables, keeping the result. A call whose argument types match an existing instance uses that instance, and instances generated from one procedure carry the same name in the compiled output.[49][50][51][52][27][28][29][30][31]

An instantiated polymorphic type that already exists for the same arguments is reused, and matching types are canonicalized.[53]

The compiler does not compare the bodies of different procedures, so separate procedures with identical bodies are not merged. Different polymorphic type signatures of one procedure can map to the same generated code when that code is equivalent, which is decided by comparing their bytecode before machine code is produced.[54][55][56]

## Structs

Supplying arguments to a struct type performs polymorphing and type inference, and an argument list may be empty. An expression whose callee is a type is treated as a struct instantiation.[57][58][59]

Whether an expression that looks like a call, such as `F(int)`, creates a struct type or calls a procedure or macro depends on what `F` names. Leaving out a required argument in a struct instantiation is an error, as in the second line here.[60][61]

```jai
Has_One_Default_One_Param :: struct (A: int, B := 2) {}
p2: Has_One_Default_One_Param;
```

[1]: @jblow-2016-05-07-demo-first-class-ish-types 0:17:44
[2]: @jblow-2017-06-27-compiler-programming-polymorphism-cleanup-3 0:37:36
[3]: @jblow-2018-05-29-wrong-turn-part-2 0:05:49
[4]: @jblow-stream-2019-01-29-compiler-profilin 0:30:43
[5]: @valigo-2025-10-22-advanced-jai-metaprogramming 2:42:52
[6]: @jblow-stream-2019-09-04-compiler-bug-divestment-program 1:35:41
[7]: @jblow-stream-2019-01-29-compiler-programming-polymorphism-cleanup 0:08:22
[8]: @jblow-2017-06-26-compiler-programming-prep-polymorphism-cleanup 0:10:42
[9]: @jblow-2018-05-29-robustness-advanced-polymorphism-cases 1:07:38
[10]: @jblow-2018-05-29-robustness-advanced-polymorphism-cases 1:07:31
[11]: @jblow-2018-05-29-wrong-turn-part-1 0:13:34
[12]: @jblow-2018-05-29-robustness-advanced-polymorphism-cases 1:08:14
[13]: @jblow-stream-2020-12-04-compiler-lets-do-annoying-restructuring-that 0:18:11
[14]: @jblow-2016-09-01-demo-quick-lambdas-looping-polymorph-solver 0:41:09
[15]: @jblow-stream-2020-12-04-compiler-lets-do-annoying-restructuring-that 0:21:25
[16]: @lambdaconf-2025-07-09-jonathan-blow-jai-demo-design-explanation 0:47:13
[17]: @jblow-stream-2019-09-04-compiler-bug-divestment-program 1:13:56
[18]: @jblow-2017-06-26-compiler-programming-prep-polymorphism-cleanup 0:11:35
[19]: @jblow-2017-06-26-compiler-programming-prep-polymorphism-cleanup 0:11:55
[20]: @jblow-stream-2019-01-29-compiler-profilin 0:16:16
[21]: @jblow-stream-2020-01-08-programming-compiler-stuff 3:15:17
[22]: @jblow-stream-2019-01-29-game-engine-programming-compile-time-checks-bhgbcjiaq8 0:39:22
[23]: @jblow-stream-2019-01-11-compiler-programming-polymorphism-cleanup 0:15:54
[24]: @jblow-stream-2020-01-08-evening-movement-debugging 1:13:11
[25]: @jblow-2016-09-29-q-llvm-back-end-speed-overview 0:18:32
[26]: @jblow-stream-2019-09-04-compiler-restructuration 0:27:52
[27]: @jblow-2020-03-30-discussion-making-programming-language-parsers 2:02:23
[28]: @jblow-stream-2019-01-29-game-engine-programming-animation-control 1:10:11
[29]: @jblow-2016-05-21-q-iterators-overloading-x-polymorphism 0:16:05
[30]: @jblow-2019-08-18-compiler-q-macros-iteration 0:28:24
[31]: @jblow-stream-2020-06-22-morning-compiler-improvement 1:46:00
[32]: @jblow-stream-2019-01-29-compiler-profilin 0:21:23
[33]: @jblow-stream-2020-06-22-programming-discussion-making-programming 2:42:40
[34]: @jblow-2018-05-29-wrong-turn-part-1 0:22:29
[35]: @jblow-stream-2019-01-29-compiler-debugging 0:47:11
[36]: @jblow-2017-06-27-polymorphism-cleanup-6 0:48:27
[37]: @jblow-2016-09-01-demo-quick-lambdas-looping-polymorph-solver 0:47:00
[38]: @jblow-stream-2021-11-30-documentapalooza-day-2 1:46:42
[39]: @jblow-stream-2021-03-24-how-score 0:34:42
[40]: @jblow-stream-2019-01-29-big-compiler-refactor 1:14:49
[41]: @jblow-stream-2022-03-15-delivering-value-people 1:19:15
[42]: @jblow-2016-05-23-discussion-iteration 0:20:55
[43]: @jblow-stream-2019-01-29-demo-implicit-polymorphism-stronger-type-info 0:32:26
[44]: @jblow-stream-2023-07-14-treemap-viewer-part-7-last 0:10:34
[45]: @jblow-stream-2019-01-29-compiler-debugging-simplification-programming 1:09:01
[46]: @jblow-2018-05-29-wrong-turn-part-1 0:26:57
[47]: @jblow-stream-2021-11-30-documentapalooza-day-2 0:20:23
[48]: @jblow-stream-2021-12-10-documenting-continued 0:17:04
[49]: @jblow-stream-2021-11-30-documentapalooza-day-2 2:08:40
[50]: @jblow-stream-2021-11-30-documentapalooza-day-2 2:08:58
[51]: @jblow-2023-05-15-treemap-viewer-part-7-last 0:03:38
[52]: @jblow-2017-06-26-compiler-programming-polymorphism-cleanup-1 1:26:20
[53]: @jblow-stream-2019-01-29-compiler-programming-4 0:14:51
[54]: @jblow-stream-2019-01-29-game-engine-programming-sound-hud 1:57:13
[55]: @jblow-2015-04-01-polymorphic-procedures-part-1 0:32:08
[56]: @jblow-2015-04-01-polymorphic-procedures-part-1 0:33:55
[57]: @jblow-stream-2020-01-08-programming-compiler-stuff 0:57:29
[58]: @jblow-stream-2021-06-07-editing-text-files-2 0:53:14
[59]: @jblow-stream-2021-06-07-editing-text-files-2 0:52:49
[60]: @jblow-stream-2020-12-04-more-kompilerkleanup 0:21:25
[61]: @jblow-stream-2019-01-29-robustness-weird-polymorphism-cases 2:58:33
