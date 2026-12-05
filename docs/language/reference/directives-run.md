# #run

The `#run` directive and `#run_and_insert`.

## Form

A `#run` takes an expression, a procedure call, or a block as its operand. The operand runs at compile time, and arbitrary code may run this way, including code that loads a DLL dynamically. A `#run` can execute any code in the program once that code has been compiled far enough to run. [@data-types-variables-2026-11-20-learning-jai-programming-episode-3, 0:29:00] [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 4:12:15] [@judah-2023-04-14-jai-w-judah-001-insert-run, 0:01:02] [@compiler-options-memory-2026-11-19-learning-jai-programming-episode-2, 0:53:30] [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 2:31:01] [@jblow-stream-2023-06-28-programming-language-user-q, 0:17:10]

The contents of a `#run` block execute at compile time, and the block need not produce a value. The following block shows the form of a `#run` with a block operand. [@judah-2023-04-14-jai-w-judah-001-insert-run, 0:01:02]

```jai
#run { ... }
```

## Compile-time execution

The compiler parses the code given to a `#run` and executes it during compilation. Individual pieces of Jai code can be chosen for either compile-time or runtime execution, and a `#run` expression may also be used as the condition of an `#if`. [@compiler-options-memory-2026-11-19-learning-jai-programming-episode-2, 0:30:42] [@compiler-options-memory-2026-11-19-learning-jai-programming-episode-2, 0:48:00] [@unofficial-abner-coimbre-2019-01-11-2-jai-wednesday-workspaces, 1:03:16] [@jblow-stream-modern-c, 1:49:54]

## Constants

Each result of a `#run` expression, including a result of a `#run` block, is fixed during compilation and acts as a compile-time constant. A declaration written with `::` binds its name to that value. [@data-types-variables-2026-11-20-learning-jai-programming-episode-3, 0:29:00] [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:37:34] [@nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language, 0:26:34]

## Procedure calls

A `#run` applied to a procedure call invokes that procedure at compile time, and the return value is available to the surrounding code. On reaching such a `#run`, the compiler compiles whatever the procedure requires. Code that follows a `#run` is placed in an anonymous procedure that invokes the code preceding it. [@tsoding-daily-2022-06-22-migrating-from-zig-jai, 0:15:17] [@jblow-2014-12-11-demo-iteration-arrays-uninitialized-values-enums, 0:04:18] [@jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen, 3:37:15] [@jblow-stream-2022-01-01-making-value-people, 1:47:16]

When the operand is a procedure call returning several values, every returned value is passed along. The following assignment receives three values from one `#run` call. [@jblow-stream-2021-07-11-someday-we-will-have-created-enough, 1:17:14]

```jai
a, b, c := #run proc_returning_three_values();
```

## Run blocks

A `run` block executes during compilation when the compiler compiles the function that contains it, and its result becomes a constant. Inserting code into the program is not required for `run`. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 4:05:19] [@valigo-2026-01-27-worst-thing-about-writing-c, 0:18:02] [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 0:44:36]

Code executed by `run` at compile time may assign to variables. A `run` expression evaluates to a value that is assigned during compilation. The following line shows a `run` expression with a return statement. [@valigo-2025-10-19-test-runner-from-scratch-advanced, 1:14:55] [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 0:44:41]

```jai
a : run int { return 5; }
```

Nested `run` blocks are permitted. The order in which sibling `run` blocks execute is not guaranteed. A `run stallable` block holds until the things it depends on are ready. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 4:06:33] [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 4:07:12] [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 4:05:56]

## Values and types

A procedure run through `#run` may return a type during compilation. A 32-bit signed integer returned by a `#run` can be captured for use at runtime. [@valigo-2026-06-16-power-simplicity-jai, 0:34:17] [@jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen, 3:10:30]

Values and intermediate results generated while `#run` is processed may be included in the executable, and code and files used in that processing may also end up in it. [@reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1, 40] [@jblow-stream-2023-02-18-compiler-q-people, 0:12:28]

A `#run` directive or metaprogram can insert code into the program at any time. A source location value used in a `#run` may be treated as runtime-only if the compiler has not produced it as a compile-time literal. [@jblow-stream-2020-12-03-programming-4, 0:21:30] [@jblow-stream-2020-06-22-metaprogramming-further-work-command-line, 0:53:30]

## Scope

Inside a constant scope, a `#run` can reach a constant defined in that same scope, because the procedure created for it runs during compilation. Locals from an enclosing stack frame cannot be referenced inside a `#run` procedure, because closures are unsupported. [@jblow-stream-2021-11-30-documentapalooza-day-2, 3:11:09] [@valigo-2026-05-19-world-not-ready-jai, 0:25:22]

A `#run` written inside a macro definition is not executed while that definition is being processed. Within a struct, a `#run` is evaluated with the type parameters already fixed by each instantiation. [@jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re, 3:27:55] [@jblow-stream-2021-06-18-bugsnax-involving-polymorphic-structs, 1:09:30]

Global state changed by compile-time code is not saved when the program starts. A global variable written by one `#run` is reset for every `#run`. [@jblow-stream-2019-01-29-compiler-debugging-simplification-7, 0:42:42] [@jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen, 2:35:06]

## Multiple directives

A source file may contain several `#run` directives. A build string generated by a `#run` is lexically scoped to a freshly created file, so private declarations from the file that contained the `#run` are not visible to it. [@jblow-stream-2021-11-21-changing-laws-universe, 1:41:41] [@jblow-stream-modern-c, 1:33:25]

## Nesting and strings

A `#run` can be nested through arbitrarily many layers of compile-time execution, and nested `#run` calls resolve successfully. [@tsoding-daily-2025-07-19-jai-meta-programming-wild, 0:44:59] [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 4:14:30]

Through `#run`, string literals can be joined while the program compiles. Compile-time operations can then transform the joined string. [@jblow-stream-2019-01-29-compiler-demo-small-features-improvements, 1:48:25] [@jblow-2018-06-06-q-after-compiler-demo-small-features, 0:35:43]

## Execution location

Output written by code executed by a `#run` is shown before linking begins. Each time a file is loaded, the `#run` directives it contains are executed again. [@valigo-2026-05-19-world-not-ready-jai, 0:11:58] [@jblow-stream-2021-04-15-fix-buges-ship, 1:27:47]

On Windows, a `#run` that brings in a file uses the Windows variant of the relevant code. A `#run` can read the compiler's top-level command-line arguments and select its behaviour based on the argument it finds. [@jblow-stream-2023-06-28-programming-language-user-q, 0:50:42] [@jblow-stream-2022-07-07-bananas-resurrections, 4:12:43]

The workspace used by a `#run` is the workspace that holds the code containing it, and that run may call a procedure located in its own workspace. [@jblow-stream-2019-09-04-compiler-restructuration, 0:34:37] [@jblow-stream-2019-09-04-compiler-restructuration, 0:35:04]

Writing `#run.host` makes the run use the host's shadow workspace while cross-compiling. A `#run` executing in the target workspace without `#run.host` has limited capabilities, and advanced operations may produce errors. The one-line `run return foo` can run without `#run.host` because it has no contact with the surrounding environment. The following line shows that statement. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:15:11] [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:16:11] [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:16:14]

```jai
run return foo
```

## Scheduling

A `#run` is scheduled apart from its enclosing procedure body, and it may run without waiting on the main loop. `#run` directives do not run on separate threads. [@jblow-stream-2023-06-30-compiler-plus-ice-cream, 0:26:26] [@jblow-stream-2021-03-22-compiler-fixins, 0:50:20] [@jblow-stream-2019-09-04-compiler-programming-this-going-be-stand, 0:29:23]

A `#run` containing a procedure call waits until that procedure body has passed the run pipe before firing. The run pipe may wait recursively on other procedures, whereas passing the build pipe means only that the procedure's own bytecode has been produced. [@jblow-stream-2020-07-23-compiler-pro-gramming-pipeline-cleanup-stuff, 2:38:56] [@jblow-stream-2020-07-23-compiler-pro-gramming-pipeline-cleanup-stuff, 2:41:02]

## Dependencies and stalls

Dependencies are what the compiler consults to choose when each `#run` runs. Calls made through a function pointer are invisible to dependency tracking. [@jblow-stream-2019-01-29-compiler-work, 1:53:47] [@jblow-stream-2019-01-29-compiler-work, 1:55:34]

Invoking code that is not yet buildable, through a function pointer, can force a `#run` to stall. A stalled `#run` is resumed ahead of any other `#run`. [@jblow-2023-05-09-programming-language-q-april-2023, 0:12:53] [@jblow-stream-2019-01-29-compiler-work, 1:47:41]

Run directives can become stuck while waiting for each other. A circular dependency error may be reported when run directives wait on one another to insert names. A `#run` calling `get_global_data` can be part of a cycle of dependencies if the invoked code needs data that this same directive generates. [@jblow-stream-2020-07-23-compiler-pro-gramming-pipeline-cleanup-stuff, 2:26:12] [@jblow-2020-12-06-q-programming-language-users, 1:28:40] [@jblow-stream-2022-03-13-ui-situation, 0:25:04]

## Stallable directives

The `stallable` flag is written as `#run,stallable`, and `#assert` accepts it as well. With the flag present, work can continue when two directives would otherwise block one another. A stallable directive can be halted and then restarted, and the global state it sees may have been altered in between. Its global variables need not be reset. Run directives lacking the flag keep being processed by the compiler. [@jblow-stream-2021-03-22-sidney-coleman-tuesdays, 0:15:55] [@jblow-stream-2021-03-22-compiler-fixins, 5:00:49] [@jblow-stream-2021-03-22-compiler-fixins, 1:16:12] [@jblow-stream-2021-03-22-compiler-fixins, 1:17:07] [@jblow-stream-2021-03-22-compiler-fixins, 4:42:17]

## `#run_and_insert`

The compiler does not provide `#run_and_insert`. Equivalent functionality is expressed as `#insert #run (expression)`, and the following line shows that form. [@jblow-stream-2020-12-03-programming-compiler-improvementing-also-chai, 3:39:08]

```jai
#insert #run (expression)
```

## Errors

If the body of a `#run` crashes during compile-time execution, the report can include a backtrace through the user-level program. The message also indicates that the failure occurred while code ran at compile time. A failed assertion inside a `#run` leaves the interactive debugger closed, because opening it automatically would hamper automation. [@jblow-2023-05-15-treemap-viewer-part-3, 4:19:18] [@jblow-stream-2021-06-21-morning-bugsnax, 2:04:44]

A procedure is compiled before its execution, so a compile error in that procedure can surface before the error message the run was intended to produce. When `#run` directives instantiate distinct polymorphs, they can be handled in parallel, so an error from one polymorph may occur before either directive runs. [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 0:51:56] [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 0:57:49]
