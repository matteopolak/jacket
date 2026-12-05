# #run

The `#run` directive and `#run_and_insert`.

## Compile-time execution

Code attached to a `#run` is executed during compilation, and arbitrary code may be executed this way. [@compiler-options-memory-2026-11-19-learning-jai-programming-episode-2, 0:53:30] [@tsoding-daily-2025-07-19-jai-meta-programming-wild, 0:08:04] [@jblow-2018-02-13-demo-arguments-after-varargs-array-bool, 0:09:21]

Code can be parsed and run through `#run` while compilation is in progress. [@compiler-options-memory-2026-11-19-learning-jai-programming-episode-2, 0:30:42] [@compiler-options-memory-2026-11-19-learning-jai-programming-episode-2, 0:48:00] [@tsoding-daily-2025-07-19-jai-meta-programming-wild, 0:08:27]

Any part of the program may be run by `#run` once that part has been compiled far enough to execute. [@jblow-stream-2023-06-28-programming-language-user-q, 0:17:10] [@jblow-2023-05-09-programming-language-q-april-2023, 0:11:35]

The total time spent executing `#run` directives is included in the compiler's time report. [@jblow-stream-2023-08-24-chaice-cream-plus-compiler, 1:32:44] [@jblow-stream-2023-08-21-compiler, 1:47:11]

## Forms

Without the hash, `run` evaluates Jai code during compilation and gives a constant result. [@valigo-2026-01-27-worst-thing-about-writing-c, 0:18:02]

Code under `run` is placed inside an anonymous procedure, and the body of that procedure is the code itself. [@jblow-stream-2020-01-08-evening-compiler-improvement, 1:48:01]

The `run` form does not require inserting any code. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 0:44:36]

The value produced by a `run` expression is bound at compile time. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 0:44:41]

```jai
a : run int { return 5; }
```

Compile-time code may assign values to variables by way of `run`. [@valigo-2025-10-19-test-runner-from-scratch-advanced, 1:14:55]

## Procedure calls

Applied to a procedure call, `#run` executes that procedure during compilation, along with any other code it needs. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 4:12:15] [@jblow-2014-12-11-demo-iteration-arrays-uninitialized-values-enums, 0:04:18]

```jai
#run foo("bar");
```

The value a procedure returns from `#run` is available to the surrounding code. [@tsoding-daily-2022-06-22-migrating-from-zig-jai, 0:15:17]

When the called procedure returns several values, `#run` forwards all of them. [@jblow-stream-2021-07-11-someday-we-will-have-created-enough, 1:17:14]

The assignment below binds three results from one call. [@jblow-stream-2021-07-11-someday-we-will-have-created-enough, 1:17:14]

```jai
a, b, c := #run proc_returning_three_values();
```

## Blocks

A `#run` followed by a block runs that block during compilation, and the block need not return a value. [@judah-2023-04-14-jai-w-judah-001-insert-run, 0:01:02]

```jai
#run { ... }
```

The results of a `#run` block can be stored in a compile-time constant. [@nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language, 0:26:34]

## Expressions and constants

Applied to an expression, `#run` evaluates it during compilation, including when it sits inside a larger expression, and the result is a compile-time constant. [@data-types-variables-2026-11-20-learning-jai-programming-episode-3, 0:29:00] [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:37:34] [@jblow-stream-2025-03-19-macrodata-refinement, 0:22:56]

A `#run` declaration with a return type and a body is assigned the value that the body returns, computed at compile time. [@reddit-2024-12-19-minor-syntax-question-m2v3di7]

```jai
ident0 :: #run -> int {
// do stuff...
return 1;
} // Result of code ran at compile time.
```

In a procedure's signature, a `#run` expression can compute the argument of a parameterized return type. [@jblow-stream-2025-03-19-overtime-contingency-protocol, 1:17:10]

```jai
operator* :: (a: $Q1/Quantity, b: $Q2/Quantity) -> Quantity(#run Q1.UNIT+Q2.UNIT)
```

## Results and values

A procedure run by `#run` can yield a type during compilation. [@valigo-2026-06-16-power-simplicity-jai, 0:34:17]

The result of a `#run` expression can serve as the condition of an `#if`. [@jblow-stream-2019-10-01-modern-c, 1:49:54]

A `#run` can join string literals during compilation, and compile-time operations can then transform the joined text. [@jblow-2018-06-06-q-after-compiler-demo-small-features, 0:35:43]

A procedure run by `#run` may return a struct whose contents include an array, without the compiler failing. [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard-lnwkzb7vbk, 3:21:54]

On a Windows host, a `#run` that reads a file picks the Windows variant of the relevant code. [@jblow-stream-2023-06-28-programming-language-user-q, 0:50:42]

A `#run` can read the compiler's top-level command-line arguments. [@jblow-stream-2022-07-07-bananas-resurrections, 4:12:43]

A default context is established for each `#run` directive when it is created. [@jblow-stream-2021-03-21-compiler-bug-fixprovement, 0:19:13]

A source location value used in `run` is treated as runtime-only unless the compiler emits it as a compile-time literal. [@jblow-stream-2020-06-22-metaprogramming-further-work-command-line, 0:53:30]

A `#run` can produce a 32-bit signed integer, and that integer may be bound to a name used at run time. [@jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen, 3:10:30]

Work performed in an initialization step run by `#run` happens during compilation, so it adds no run-time cost. [@jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm, 1:40:48]

## Ordering and stalling

A `#run` whose contents include a procedure call holds until that procedure's body has cleared the run pipe, and then it fires. [@jblow-stream-2020-07-23-compiler-pro-gramming-pipeline-cleanup-stuff, 2:38:56]

Dependencies determine when the compiler runs each `#run`. [@jblow-stream-2019-01-29-compiler-work, 1:53:47]

A `#run` is scheduled on its own, separately from the rest of the procedure that contains it. [@jblow-stream-2023-06-30-compiler-plus-ice-cream, 0:26:26]

A `run` block is executed while the procedure that contains it is being compiled. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 4:05:19]

A `#run` that refers to a procedure needs that procedure forward-declared. [@jblow-stream-2019-01-29-big-compiler-refactor-xldkdwrwuym, 2:20:12]

A `#run` written inside a macro's definition does not execute while that definition is still in progress. [@jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re, 3:27:55]

No order is guaranteed between sibling `run` blocks. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 4:07:12]

The compiler can wait on a `#run` directive. [@jblow-stream-2020-08-21-programming-ocean-graphics-kinds-stuff, 0:35:20]

When a `#run` stalls, the compiler resumes it before attempting any other pending `#run`. [@jblow-stream-2019-01-29-compiler-work, 1:47:41]

The compiler keeps processing `#run` directives that lack the stallable flag. [@jblow-stream-2021-03-22-compiler-fixins, 4:42:17]

A `#run` can remain blocked until other `#run` directives have executed. [@jblow-stream-2020-07-23-compiler-pro-gramming-pipeline-cleanup-stuff, 2:26:12]

A `#run` may stall while it waits for a type that a `modify` directive produces for a polymorphic procedure. [@jblow-stream-2021-03-22-compiler-fixins, 2:07:42]

A `#run` that reaches code through a function pointer may stall while that code is not yet buildable. [@jblow-2023-05-09-programming-language-q-april-2023, 0:12:53]

The dependency system does not detect a compile-time call that goes through a function pointer. [@jblow-stream-2019-01-29-compiler-work, 1:55:34]

A circular dependency error may be reported when `#run` directives wait on one another while inserting names. [@jblow-2020-12-06-q-programming-language-users, 1:28:40]

### Stallable

Setting the stallable flag lets two `#run` directives that would block each other both continue. [@jblow-stream-2021-03-22-rescuing-sidney-coleman-from-purgatory-3, 4:14:41] [@jblow-stream-2021-03-22-compiler-fixins, 5:00:49]

The same flag is also accepted on `#assert` directives. [@jblow-stream-2021-03-22-rescuing-sidney-coleman-from-purgatory-3, 4:35:01]

The flag follows `#run` after a comma. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 0:01:52] [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 0:02:03]

```jai
#run,stallable
```

A `#run` marked stallable can stall and restart, and global state may change while it waits. [@jblow-stream-2021-03-22-compiler-fixins, 1:16:12]

A `run stallable` block waits until the things it depends on are ready. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 4:05:56]

```jai
run stallable
```

## Globals and scope

Each `#run` directive resets the globals that an earlier `#run` wrote, except that a stallable `#run` need not reset them. [@jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen, 2:35:06] [@jblow-stream-2021-03-22-compiler-fixins, 1:17:07]

Changes that compile-time code makes to global state are not kept when the program starts. [@jblow-stream-2019-01-29-compiler-debugging-simplification-7, 0:42:42]

A variable in an enclosing stack frame cannot be used by a procedure that a `#run` executes, since closures are unsupported. [@valigo-2026-05-19-world-not-ready-jai, 0:25:22]

A `#run` written in a constant scope can use constants declared in that scope, because the procedure it generates is executed during compilation. [@jblow-stream-2021-11-30-documentapalooza-day-2, 3:11:09]

Code inside a struct executes once the struct's type parameters are fixed, at instantiation. [@jblow-stream-2021-06-18-bugsnax-involving-polymorphic-structs, 1:09:30]

Every `#run` in a file executes again each time that file is loaded. [@jblow-stream-2021-04-15-fix-buges-ship, 1:27:47]

A global variable may be supplied as a parameter to a procedure launched with `run`. [@jblow-2018-09-22-game-engine-programming-animation-enhancements, 1:50:00]

Code produced as a build string by `#run` is lexically scoped to a new file, and private declarations in the original file are not accessible from it. [@jblow-stream-2019-10-01-modern-c, 1:33:25]

## Workspaces and nesting

A `#run` executes in the workspace that holds the code it appears in. [@jblow-stream-2019-09-04-compiler-restructuration, 0:34:37]

A `#run` may call a procedure that lives in its own workspace. [@jblow-stream-2019-09-04-compiler-restructuration, 0:35:04]

Nested `#run` calls resolve, and nested `run` blocks are permitted. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 4:14:30] [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 4:06:33]

Compile-time execution started by a `#run` can nest through any number of layers. [@tsoding-daily-2025-07-19-jai-meta-programming-wild, 0:44:59]

## Output and effects

Values and files that take part in `#run` processing can appear in the built executable. [@jblow-stream-2023-02-18-compiler-q-people, 0:12:28] [@reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1, 40]

Code executed by `#run` may load a DLL dynamically during compilation. [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 2:31:01]

Output printed by code that a `#run` executes appears before the linker starts. [@valigo-2026-05-19-world-not-ready-jai, 0:11:58]

Code can be added to a program through `#run` or a metaprogram at any point. [@jblow-stream-2020-12-03-programming-4, 0:21:30]

Code added this way may declare new global variables. [@jblow-stream-2020-12-03-programming-4, 0:21:35]

Each `#run` completes before the program starts. [@jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen, 3:19:30]

Procedures named by `#run` are executed as build commands, and each string they generate is appended to the build. [@jblow-stream-2019-09-04-prematurely-optimizing-left-pad-js-l9xuwmbffim, 3:35:40]

```jai
s := tprint(#run %();, it);
add_build_string(s, message.workspace);
```

## Hooks

A `#run` names a procedure that the compiler calls as a user-code hook, and a source file may contain several such directives. [@jblow-stream-2021-11-21-changing-laws-universe, 1:41:41]

The build calls the hooks that `#run` directives name during its metaprogram phase. [@jblow-stream-2021-07-24-soko-ban, 1:45:14]

## Cross-compilation

Writing `#run.host` makes its code run inside the host's shadow workspace during cross-compilation. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:15:11]

Without `#run.host`, a run placed in the target workspace is restricted, and sophisticated operations can produce errors. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:16:11]

A `run` that merely returns a value runs without `#run.host`, since it has no contact with the surrounding environment. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:16:14]

```jai
run return foo
```

## `#insert #run`

A call to `Compiler.compiler_get_code` inside a `#run` uses that `#run` as its default scope. [@jblow-stream-2022-03-11-perf, 0:04:21]

`#insert #run (expression)` provides the functionality, and `#run_and_insert` is not available in the compiler. [@jblow-stream-2020-12-03-programming-compiler-improvementing-also-chai, 3:39:08]

```jai
#insert #run (expression)
```

## Errors

When a `#run` body crashes, the report can include a stack trace limited to user-level code and a note that the failure occurred while the compiler was executing it. [@jblow-2023-05-15-treemap-viewer-part-3, 4:19:18]

A failed assertion inside a `#run` does not by itself start the interactive debugger, since doing so would obstruct automation. [@jblow-stream-2021-06-21-morning-bugsnax, 2:04:44]

A procedure must be compiled before it can run, so a compile error in it may surface before the error message it was meant to print. [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 0:51:56]

Several `#run` directives, each instantiating a different polymorph, can be handled concurrently, and an error tied to a polymorph may appear before either directive executes. [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 0:57:49]

A `#run` that sets a constant from a struct parameter may cause a compiler crash. [@jblow-stream-2020-12-03-programming-compiler-bugs-then-maybe-game, 0:05:12]

The compiler should keep the action in progress when an identifier is undeclared and `#run` directives remain pending. [@jblow-2018-05-27-compiler-debugging-autopoly-fix, 0:21:07]
