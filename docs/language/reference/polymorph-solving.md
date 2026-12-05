# How polymorphic calls are matched

How a polymorphic call is matched, instantiated, shared and reused.

## Detecting polymorphic procedures

Once a header is parsed, the compiler can decide if the procedure it belongs to is polymorphic. [@jblow-stream-2019-01-29-compiler-programming-polymorphism-cleanup, 0:08:22]
A polyproposal stands for a polymorphic procedure that does not yet exist as a real procedure. [@jblow-stream-2021-03-21-compiler-programming-polymorphisthmus, 1:57:04]
The regular type-checking pass skips an uninstantiated polymorphic procedure. [@jblow-2017-06-26-compiler-programming-prep-polymorphism-cleanup, 0:10:42]

## Matching and solving

### Argument matching

Polymorphic procedures are matched through the ordinary type-matching machinery. [@jblow-2017-06-27-compiler-programming-polymorphism-cleanup-3, 0:37:36]
A call to a polymorphic procedure makes the compiler match each argument against the shape of its declaration, and dollar signs in that declaration take part in the match. [@jblow-2016-05-07-demo-first-class-ish-types, 0:17:44]
Inside a type instantiation, a dollar sign refers to a polymorphic variable. [@jblow-stream-2019-01-29-compiler-programming-polymorphism-cleanup, 0:18:01]
During pattern matching, an identifier is bound to the expression supplied for one variable. [@jblow-2018-05-29-wrong-turn-part-2, 0:05:49]
Output types take part in polymorphic resolution, alongside input types. [@valigo-2025-10-22-advanced-jai-metaprogramming, 2:42:52]

### Solver

The polymorph solver establishes the types that a call to a polymorphic function, or a use of a polymorphic struct, requires. [@jblow-stream-2020-12-04-compiler-lets-do-annoying-restructuring-that, 0:18:11]
The solver accepts incoming arguments that are themselves polymorphic. [@jblow-stream-2019-09-04-compiler-bug-divestment-program, 1:35:41]
Given a polymorphic overload, the compiler checks whether its polymorphic variables admit a match. [@jblow-stream-2019-01-29-compiler-profilin, 0:30:43]
Hard polymorphic matches go to a loop solver. [@jblow-2016-09-01-demo-quick-lambdas-looping-polymorph-solver, 0:41:09]
If a polymorphic procedure and a non-polymorphic procedure share a name, the compiler decides which one is the better match. [@lambdaconf-2025-07-09-jonathan-blow-jai-demo-design-explanation, 0:47:13]
Resolving an optional argument's type is part of polymorph resolution, because the compiler needs to know that type. [@jblow-stream-2019-09-04-compiler-bug-divestment-program, 1:13:56]
The solver tags a literal of type `inst T` as polymorphic. [@jblow-stream-2019-01-29-compiler-bug-fixin-5b0q3yi2jzy, 2:26:03]
A `Wanted` flag marks a value as polymorphic during solving. [@jblow-stream-2019-01-29-compiler-debugging, 1:01:49]

## Match state

The compiler keeps track of how far polymorph matching has advanced, in a dedicated state named polymorph match progress. [@jblow-stream-2020-12-04-compiler-lets-do-annoying-restructuring-that, 0:54:01]
If an argument of a polymorphic struct or procedure lacks a match status, an array of per-argument polymorph statuses is created when none is present, the entry for that argument is filled, and every other entry is null. [@jblow-2018-05-29-wrong-turn-part-2, 0:17:08]
The polymorph match status is hierarchical, so every polymorphic object carries its own collection of variables. [@jblow-2018-05-29-wrong-turn-part-2, 0:13:26]

## Compile-time evaluation

Settling a polymorphic type may depend on running code at compile time, after which the compiler may revisit that step later. [@jblow-stream-2020-12-04-compiler-lets-do-annoying-restructuring-that, 0:21:25]

## Instantiation

### Creating an instance

A call that names types for a polymorphic procedure yields an instance: the nodes are duplicated and type values are assigned to them. [@jblow-2017-06-26-compiler-programming-prep-polymorphism-cleanup, 0:11:35]
The polymorphic procedure itself stays unchanged when an instance is created. [@jblow-2017-06-26-compiler-programming-prep-polymorphism-cleanup, 0:11:55]
When a call supplies a type, the syntax tree is duplicated, and the inferred type goes into a constants block before inference runs. [@jblow-stream-2019-01-29-compiler-profilin, 0:16:16]
A polymorph is made by copying the procedure, and the copy is discarded if it duplicates an existing polymorph. [@jblow-stream-2019-01-29-compiler-profilin, 0:21:23]
The compiler builds a new syntax tree for an instance and runs it through the pipeline again. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 2:42:40]
Every polymorph of a procedure causes the compiler to duplicate the whole of that procedure. [@jblow-stream-2019-09-04-compiler-cleanup-patrol, 3:31:51]
A copied procedure gets its type worked out a second time, and that work may yield when the type is not yet ready. [@jblow-2018-05-29-wrong-turn-part-1, 0:22:29]

### Inference and failure

A function is polymorphed in two passes, and each pass instantiates it. [@jblow-2017-06-26-compiler-programming-polymorphism-cleanup-1, 2:01:37]
Inference does not run while polymorph variables are still outstanding after arguments are applied. [@jblow-2017-06-27-polymorphism-cleanup-6, 0:48:27]
If a struct is not ready, the compiler may return early without polymorphing the whole function. [@jblow-2018-01-07-compiler-debugging, 2:01:22]
When inference cannot finish for a new polymorph, the polymorph is undone, since the procedure counts as not ready. [@jblow-stream-2019-01-29-compiler-debugging, 0:47:11]
After specialization, the variable `x` holds an ordinary procedure type, not a polymorphic one that keeps matching variables. [@jblow-2016-09-01-demo-quick-lambdas-looping-polymorph-solver, 0:47:00]
The compiler reports messages for each specialized version of a polymorphic procedure. [@jblow-2016-03-04-q-code-modification, 0:02:30]

## Sharing and reuse

Given a matching argument set, the compiler reuses a polymorphic type that was already instantiated and canonicalizes equivalent types. [@jblow-stream-2019-01-29-compiler-programming-4, 0:14:51]
A call whose type already has an instance of the procedure reuses that instance. [@jblow-2017-06-26-compiler-programming-prep-polymorphism-cleanup, 0:12:12]
A given polymorphic procedure is compiled once for each set of type variables, and code for one instantiation is generated once, even when several call sites use it. [@jblow-stream-2021-11-30-documentapalooza-day-2, 2:08:40] [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:28:21]
Different polymorphs of one procedure text are merged, but separate procedures with identical bodies are not compared with each other. [@jblow-stream-2019-01-29-game-engine-programming-sound-hud, 1:57:13]
Different polymorphic type signatures can share generated code when that code is equivalent. [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:32:08]
Before machine code is produced for a platform, generated variants are checked for bytecode equivalence. [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:33:55]

## Stealing polymorphic variables

If a procedure receives another procedure that has polymorphic variables, the receiving procedure steals those variables. [@jblow-2018-05-29-robustness-advanced-polymorphism-cases, 1:07:38]
Stealing carries polymorphic parameter names outward, through each enclosing procedure, until the top level is reached. [@jblow-2018-05-29-robustness-advanced-polymorphism-cases, 1:07:31]
Stealing takes place after parsing, and type checking must come after stealing. [@jblow-2018-05-29-robustness-advanced-polymorphism-cases, 1:08:14]

## Structs

### Struct instantiation

A struct instantiation may have an empty argument list. [@jblow-stream-2021-06-07-editing-text-files-2, 0:53:14]
The arguments of a struct instantiation are transferred away from their block, which is left empty. [@jblow-stream-2021-06-21-morning-bugsnax, 1:34:05]
Supplying arguments when a struct type is instantiated runs a polymorph, followed by type inference. [@jblow-stream-2020-01-08-programming-compiler-stuff, 0:57:29]
When a procedure expression is a type, the compiler treats the expression as a struct instantiation. [@jblow-stream-2021-06-07-editing-text-files-2, 0:52:49]
Call-like syntax can stand for a struct instantiation or a macro invocation, so the syntax alone does not determine the type of `f`. [@jblow-stream-2020-12-04-more-kompilerkleanup, 0:21:25]
A concrete struct that can be used at runtime has no unspecified members, whereas a polymorph struct exposes its parameters. [@tsoding-daily-2026-01-20-type-reflections-jai, 0:44:52]
The compiler reports an error for a struct instantiation that omits a required argument. [@jblow-stream-2019-01-29-robustness-weird-polymorphism-cases, 2:58:33]

```jai
p2: Has_One_Default_One_Param;
```

### Dynamic specialization and respecialization

Only structs are subject to dynamic specialization. [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 1:27:49]
The `respecialize` operation is executed only during compilation and produces a new struct. [@jblow-2017-10-05-compiler-debugging-2, 0:51:57]
A struct that `respecialize` produces must be finished immediately, because a procedure may consult its metadata before the struct moves through the ordinary pipeline. [@jblow-2017-10-05-compiler-debugging-2, 0:52:13]
The struct that `respecialize` returns can be one that was already created when a polymorph match succeeds. [@jblow-2017-10-05-compiler-debugging-2, 1:07:44]

## Errors and limits

Polymorphism nested more than one level deep is not handled. [@jblow-stream-2019-01-29-big-structural-change-again-compiler-uh, 0:12:09]
The compiler can report that a polymorph match failed for the left operand of a binary operator. [@jblow-stream-2022-01-12-dangerous-nights-crew, 1:16:13]
An unhandled case met while polymorph matching a call can make the compiler emit an internal error. [@jblow-stream-2022-01-12-dangerous-nights-crew, 1:18:09]
Resolution of a call can get stuck in an endless loop inside the polymorph solver. [@jblow-2018-05-29-robustness-advanced-polymorphism-cases, 1:44:23]

## Reports

A report is emitted whenever a polymorph is tried for a call site. [@jblow-stream-2025-05-03-gaming-now-compiler-later, 6:02:51]
The `POLYMORPH_MATCH` info flag makes the compiler report a polymorphic call that matches an already generated call. [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:30:19]
The polymorphism report tallies potentially polymorphic calls, solver invocations, and solver results that match correctly, and presents polymorph information as a data structure. [@jblow-clips-2026-10-03-jonathan-blow-cost-language-features, 0:03:28] [@jblow-stream-2023-03-29-programming-language-q, 0:39:44]
