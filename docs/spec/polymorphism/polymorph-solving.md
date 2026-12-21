# How polymorphic calls are matched

How a polymorphic call is matched, instantiated, shared and reused.

## Matching calls

Each argument of a call to a polymorphic procedure is matched against the shape of its declared parameter. Within a type instantiation, a dollar sign refers to a polymorphic variable. Matching uses the ordinary type-matching system, and during pattern matching an identifier is bound to the expression that supplies one variable.[1][2][3][4]

Considering a polymorphic overload, the compiler checks whether each of its polymorphic variables admits a match. Polymorphic resolution takes output types into account as well as input values, and an argument supplied to a call may itself be polymorphic.[5][6][7]

## Detection of polymorphic procedures

Whether a procedure is polymorphic can be determined once its header has been parsed. The ordinary type-checking pass does not examine a polymorphic procedure until it is instantiated.[8][9]

## Stealing polymorphic variables

When a procedure takes another procedure that has polymorphic variables as an argument, the outer procedure takes ownership of those variables. The names of those variables travel outward through each enclosing procedure and stop at the top level, and the variables are moved up into the outermost enclosing procedure. Stealing happens after parsing, and type checking must come after it.[10][11][12][13]

## Solving and resolution

### Solver

The polymorph solver determines types at a call to a polymorphic function and at each use of a polymorphic struct. Harder cases, such as a polymorphic argument paired with a polymorphic type that sits inside a procedure argument, are handled by a loop solver.[14][15]

### Resolution

Compile-time execution may be needed while a polymorphic type is being resolved, and the compiler then returns to that resolution at a later point. If a polymorphic procedure and a plain procedure share one name, the compiler decides which candidate is the better fit. The type of an optional argument is resolved during polymorph resolution, because the compiler needs that type at that point.[16][17][18]

## Instantiation

A call that supplies types to a polymorphic procedure produces an instance. The compiler copies the procedure's syntax nodes and assigns type values in the copy, so the original procedure stays unchanged. Before type inference runs, the type to be inferred is bound within a constants block of the copy.[19][20][21]

The compiler makes the copy before it checks whether a candidate instance duplicates one already generated, and it discards the copy when a duplicate is found. The new procedure's syntax tree then goes back through the compiler pipeline.[22][23]

Once the copy exists, the procedure's type is inferred again, and inference can have to wait when a type it depends on is not yet ready. If inference fails, the polymorph is rolled back, since it is not ready. A polymorphic procedure is not inferred while polymorph variables remain outstanding after its arguments are applied. After specialization, a procedure value has the ordinary procedure type and not a polymorphic one that carries matching variables.[24][25][26][27]

## Reuse and deduplication

The compiler compiles a particular polymorphic procedure only once for each combination of type variables. A call whose argument types match an existing instance uses that instance instead of creating a new one. Instances generated from one polymorphic procedure carry the same name in the compiled output.[28][29][30]

An instantiated polymorphic type that already exists for the same arguments is reused, and matching types are canonicalized. A struct returned by `respecialize` may already exist at the moment a polymorph match is located.[31][32]

Different polymorphs of the same procedure text are deduplicated. The compiler does not compare the bodies of different procedures, so separate procedures with identical bodies are not merged. Different polymorphic type signatures can map to the same generated code when that code is equivalent. Generated variants are compared for equivalent bytecode before platform machine code is produced.[33][34][35]

## Structs

### Struct instantiation

Supplying arguments to a struct type performs polymorphing and type inference, and an argument list may be empty. An expression whose callee is a type is treated as a struct instantiation.[36][37][38]

A concrete struct that is usable at runtime has no unspecified members. A polymorph struct, by contrast, exposes its parameters.[39]

Its form alone leaves the type of `f` undetermined, since an expression resembling a call may create a struct or run a macro. Leaving out a required argument in a struct instantiation is an error that the compiler reports, as the example below shows.[40][41]

```jai
p2: Has_One_Default_One_Param;
```

### Respecialize

`respecialize` runs only at compile time and produces a new struct. Dynamic specialization is restricted to structs. A struct created this way must be completed before a procedure uses it.[42][43][44]

## Errors and limits

The compiler can report that polymorph matching failed for the left operand of a binary operator. Polymorphism whose nesting exceeds one level is outside what the compiler supports.[45][46]

[1]: @jblow-2016-05-07-demo-first-class-ish-types 0:17:44
[2]: @jblow-2017-06-27-compiler-programming-polymorphism-cleanup-3 0:37:36
[3]: @jblow-2018-05-29-wrong-turn-part-2 0:05:49
[4]: @jblow-stream-2019-01-29-compiler-programming-polymorphism-cleanup 0:18:01
[5]: @jblow-stream-2019-01-29-compiler-profilin 0:30:43
[6]: @valigo-2025-10-22-advanced-jai-metaprogramming 2:42:52
[7]: @jblow-stream-2019-09-04-compiler-bug-divestment-program 1:35:41
[8]: @jblow-stream-2019-01-29-compiler-programming-polymorphism-cleanup 0:08:22
[9]: @jblow-2017-06-26-compiler-programming-prep-polymorphism-cleanup 0:10:42
[10]: @jblow-2018-05-29-robustness-advanced-polymorphism-cases 1:07:38
[11]: @jblow-2018-05-29-robustness-advanced-polymorphism-cases 1:07:31
[12]: @jblow-2018-05-29-wrong-turn-part-1 0:13:34
[13]: @jblow-2018-05-29-robustness-advanced-polymorphism-cases 1:08:14
[14]: @jblow-stream-2020-12-04-compiler-lets-do-annoying-restructuring-that 0:18:11
[15]: @jblow-2016-09-01-demo-quick-lambdas-looping-polymorph-solver 0:41:09
[16]: @jblow-stream-2020-12-04-compiler-lets-do-annoying-restructuring-that 0:21:25
[17]: @lambdaconf-2025-07-09-jonathan-blow-jai-demo-design-explanation 0:47:13
[18]: @jblow-stream-2019-09-04-compiler-bug-divestment-program 1:13:56
[19]: @jblow-2017-06-26-compiler-programming-prep-polymorphism-cleanup 0:11:35
[20]: @jblow-2017-06-26-compiler-programming-prep-polymorphism-cleanup 0:11:55
[21]: @jblow-stream-2019-01-29-compiler-profilin 0:16:16
[22]: @jblow-stream-2019-01-29-compiler-profilin 0:21:23
[23]: @jblow-stream-2020-06-22-programming-discussion-making-programming 2:42:40
[24]: @jblow-2018-05-29-wrong-turn-part-1 0:22:29
[25]: @jblow-stream-2019-01-29-compiler-debugging 0:47:11
[26]: @jblow-2017-06-27-polymorphism-cleanup-6 0:48:27
[27]: @jblow-2016-09-01-demo-quick-lambdas-looping-polymorph-solver 0:47:00
[28]: @jblow-stream-2021-11-30-documentapalooza-day-2 2:08:40
[29]: @jblow-stream-2021-11-30-documentapalooza-day-2 2:08:58
[30]: @jblow-2023-05-15-treemap-viewer-part-7-last 0:03:38
[31]: @jblow-stream-2019-01-29-compiler-programming-4 0:14:51
[32]: @jblow-2017-10-05-compiler-debugging-2 1:07:44
[33]: @jblow-stream-2019-01-29-game-engine-programming-sound-hud 1:57:13
[34]: @jblow-2015-04-01-polymorphic-procedures-part-1 0:32:08
[35]: @jblow-2015-04-01-polymorphic-procedures-part-1 0:33:55
[36]: @jblow-stream-2020-01-08-programming-compiler-stuff 0:57:29
[37]: @jblow-stream-2021-06-07-editing-text-files-2 0:53:14
[38]: @jblow-stream-2021-06-07-editing-text-files-2 0:52:49
[39]: @tsoding-daily-2026-01-20-type-reflections-jai 0:44:52
[40]: @jblow-stream-2020-12-04-more-kompilerkleanup 0:21:25
[41]: @jblow-stream-2019-01-29-robustness-weird-polymorphism-cases 2:58:33
[42]: @jblow-2017-10-05-compiler-debugging-2 0:51:57
[43]: @jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery 1:27:49
[44]: @jblow-stream-2019-01-29-compiler-programming-4 1:01:03
[45]: @jblow-stream-2022-01-12-dangerous-nights-crew 1:16:13
[46]: @jblow-stream-2019-01-29-big-structural-change-again-compiler-uh 0:12:09
