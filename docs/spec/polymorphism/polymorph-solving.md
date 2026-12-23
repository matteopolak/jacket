# How polymorphic calls are matched

How a polymorphic call is matched, instantiated, shared and reused.

## Matching calls

Each argument of a call to a polymorphic procedure is matched against the shape of its declared parameter. Within a type instantiation, a dollar sign refers to a polymorphic variable. Matching uses the ordinary type-matching system.[1][2][3]

Considering a polymorphic overload, the compiler checks whether each of its polymorphic variables admits a match. Polymorphic resolution takes output types into account as well as input values, and an argument supplied to a call may itself be polymorphic.[4][5][6]

## Detection of polymorphic procedures

Whether a procedure is polymorphic can be determined once its header has been parsed. The ordinary type-checking pass does not examine a polymorphic procedure until it is instantiated.[7][8]

## Stealing polymorphic variables

When a parameter is a procedure type with `$` variables, those variables belong to the outermost enclosing procedure, which solves them. This is called stealing. It happens after parsing and before type checking.[9][10][11][12]

## Solving and resolution

### Solver

The polymorph solver determines types at a call to a polymorphic function and at each use of a polymorphic struct.[13][14]

### Resolution

Compile-time execution may be needed while a polymorphic type is being resolved, and the compiler then returns to that resolution at a later point. If a polymorphic procedure and a plain procedure share one name, the compiler decides which candidate is the better fit. The type of an optional argument is resolved along with the other types.[15][16][17]

## Instantiation

A call that supplies types to a polymorphic procedure produces an instance. The compiler copies the procedure's syntax nodes and assigns type values in the copy, so the original procedure stays unchanged. Before type inference runs, the type to be inferred is bound within a constants block of the copy.[18][19][20]

The compiler makes the copy before it checks whether a candidate instance duplicates one already generated, and it discards the copy when a duplicate is found. The new procedure's syntax tree then goes back through the compiler pipeline.[21][22]

Once the copy exists, the procedure's type is inferred again, and inference can have to wait when a type it depends on is not yet ready. If inference fails, the instance is discarded. A polymorphic procedure is not inferred while polymorph variables remain outstanding after its arguments are applied. After specialization, a procedure value has the ordinary procedure type and not a polymorphic one that carries matching variables.[23][24][25][26]

## Reuse and deduplication

The compiler compiles a particular polymorphic procedure only once for each combination of type variables. A call whose argument types match an existing instance uses that instance instead of creating a new one. Instances generated from one polymorphic procedure carry the same name in the compiled output.[27][28][29]

An instantiated polymorphic type that already exists for the same arguments is reused, and matching types are canonicalized.[30]

Different polymorphs of the same procedure text are deduplicated. The compiler does not compare the bodies of different procedures, so separate procedures with identical bodies are not merged. Different polymorphic type signatures can map to the same generated code when that code is equivalent. Generated variants are compared for equivalent bytecode before platform machine code is produced.[31][32][33]

## Structs

### Struct instantiation

Supplying arguments to a struct type performs polymorphing and type inference, and an argument list may be empty. An expression whose callee is a type is treated as a struct instantiation.[34][35][36]

Whether an expression that looks like a call, such as `F(int)`, creates a struct type or calls a procedure or macro depends on what `F` names. Leaving out a required argument in a struct instantiation is an error, as the last line of the example below shows.[37][38]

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
[21]: @jblow-stream-2019-01-29-compiler-profilin 0:21:23
[22]: @jblow-stream-2020-06-22-programming-discussion-making-programming 2:42:40
[23]: @jblow-2018-05-29-wrong-turn-part-1 0:22:29
[24]: @jblow-stream-2019-01-29-compiler-debugging 0:47:11
[25]: @jblow-2017-06-27-polymorphism-cleanup-6 0:48:27
[26]: @jblow-2016-09-01-demo-quick-lambdas-looping-polymorph-solver 0:47:00
[27]: @jblow-stream-2021-11-30-documentapalooza-day-2 2:08:40
[28]: @jblow-stream-2021-11-30-documentapalooza-day-2 2:08:58
[29]: @jblow-2023-05-15-treemap-viewer-part-7-last 0:03:38
[30]: @jblow-stream-2019-01-29-compiler-programming-4 0:14:51
[31]: @jblow-stream-2019-01-29-game-engine-programming-sound-hud 1:57:13
[32]: @jblow-2015-04-01-polymorphic-procedures-part-1 0:32:08
[33]: @jblow-2015-04-01-polymorphic-procedures-part-1 0:33:55
[34]: @jblow-stream-2020-01-08-programming-compiler-stuff 0:57:29
[35]: @jblow-stream-2021-06-07-editing-text-files-2 0:53:14
[36]: @jblow-stream-2021-06-07-editing-text-files-2 0:52:49
[37]: @jblow-stream-2020-12-04-more-kompilerkleanup 0:21:25
[38]: @jblow-stream-2019-01-29-robustness-weird-polymorphism-cases 2:58:33
