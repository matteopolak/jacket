# Compile-time execution

Running code at compile time: what can run, what it can touch and what it returns.

## Execution model

### Forms and interpretation

The compiler can execute arbitrary code during compilation. [@jblow-stream-2025-02-20-compiler-work, 0:05:05] [@tsoding-daily-2025-07-19-jai-meta-programming-wild, 0:07:48]

Compile-time execution takes one of two forms: an external metaprogram running alongside the compiler, or in-program code that assigns a value the compiler then uses. [@lambdaconf-2025-07-09-jonathan-blow-jai-demo-design-explanation, 0:45:18]

Compile-time code is run by a bytecode interpreter rather than as native machine code. [@jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen, 1:03:47] [@jblow-2017-02-04-q-after-compiler-debugging, 0:15:38] [@jblow-stream-2026-01-27-compilersgiving, 1:47:35]

Compile-time execution can produce output before the program has a runtime entry point. [@tsoding-daily-2024-12-10-jai-ready-production, 0:32:36]

### Language

Programs that run during compilation are written in the same language as runtime programs, and code in Jai is valid both at compile time and at runtime. [@jblow-2016-03-04-demo-code-modification, 0:03:10] [@jblow-stream-2020-06-22-programming-discussion-making-programming, 4:12:20]

Compile-time code is ordinary code and does not depend heavily on compiler internals. [@jblow-stream-2022-01-01-making-value-people, 2:21:33]

A procedure runs the same steps at compile time as at runtime. [@jblow-stream-2020-06-22-game-programming-animation-related-stuff-7, 1:56:50]

## Expressions

Expressions are computed during compilation by default. [@hn-2022-11-23-porting-58k-lines-d-c-jai-33722903]

An expression without side effects whose value does not depend on inputs may be computed by the compiler during compilation, with the result embedded in the program. [@tsoding-daily-2021-06-03-what-functions-actually-compile, 1:26:17]

The expression below is evaluated during compilation, ahead of the linker. [@wookash-podcast-2026-01-24-jonathan-blow-sips-golden-monkey-talks, 1:25:00]

```jai
factorial(5)
```

Testing a condition that is known at compile time costs nothing at runtime. [@jblow-stream-2019-01-29-compiler-debugging-simplification-4, 0:32:04]

## Procedures

### Running and generation

A procedure may execute during compilation in order to yield a type. [@jblow-2017-02-07-compiler-debugging-x64-stuff-implicit-cast, 3:55:37]

A procedure may run during compilation while also being generated into the executable. [@software-unscripted-2025-11-15-jonathan-blow-programming-language-design, 0:21:35] [@tsoding-daily-2022-06-21-trying-jai-language-first-time, 0:09:31]

A runtime procedure is built at compile time, runs at runtime, and may contain code that runs during compilation. [@software-unscripted-2025-11-15-jonathan-blow-programming-language-design, 0:21:35]

Calls made during compile-time execution follow the Jai calling convention. [@raphael-luba-2025-07-30-smashing-bugs-compiler, 2:35:37]

All function calls made during compile-time execution are handled in one place, although that execution has several entry points. [@jblow-stream-2023-10-18-i-am-too-tired-work-this, 0:10:20]

Metacode is resolved at the moment the function is invoked. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 4:15:37]

Procedures produced at compile time belong to a scope, and the compiler offers no way to choose that scope. [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 2:37:35]

A compile-time function can inspect and change the code given to it. [@jblow-stream-2023-01-30-new-gameplay-code-stuff-megaspoilers, 1:17:51]

### External code

Compile-time execution loads a DLL dynamically and calls functions inside it. [@tsoding-daily-2026-06-11-stealing-ideas-from-nixos, 0:50:23]

Procedures that a library directive imports with the no-DLL option cannot be invoked during compilation. [@tsoding-daily-2026-04-04-raylib-from-jai, 0:28:17]

Code running at compile time may open windows, play audio and contact external devices. [@jblow-2014-10-31-demo-base-language-compile-time-execution, 1:27:35]

## Values and types

### Arguments and results

Compile-time programs accept arrays as arguments. [@jblow-2017-01-30-compiler-programming-crash-fix, 0:44:00]

Compile-time execution can return integer, float and enum values. [@jblow-stream-2021-05-25-editing-text-files-2, 1:03:16]

Compile-time execution does not return relative strings. [@jblow-stream-2021-05-25-editing-text-files-2, 1:09:30]

An array of procedures that make C calls cannot be the result of compile-time execution. [@jblow-stream-2021-05-25-editing-text-files-2, 1:37:00]

### Types

A type argument must have a value known during compilation. [@jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-1, 2:05:59]

A procedure can declare a value as required to be known during compilation. [@jblow-2018-02-13-demo-arguments-after-varargs-array-bool, 0:09:38]

For an incomplete struct, compile-time execution can yield pointers to its type information. [@jblow-stream-2023-01-31-compilermans, 2:12:38]

### Data and strings

A unique token can be created from a string during compile-time execution. [@jblow-stream-2019-01-29-im-not-sleeping-right-now-so, 1:02:40]

Strings can be changed at compile time, including by ROT13 rotation, concatenation with arbitrary text, and conversion to uppercase. [@jblow-stream-2019-01-29-compiler-demo-small-features-improvements, 1:48:34]

Data produced during compile-time execution may be placed in static storage that the program uses at runtime. [@unofficial-abner-coimbre-2019-01-11-2-jai-wednesday-workspaces, 1:03:24]

A struct has the same size in compile-time bytecode as in the target executable. [@jblow-2017-02-04-q-after-compiler-debugging, 0:16:49]

## Global state

Every compile-time execution starts with its global data reset. [@jblow-stream-2020-07-23-programming-more-nuggets, 1:46:40]

Globals set during compile-time execution are not kept for the runtime program. [@jblow-stream-2020-07-23-programming-more-nuggets, 1:47:04]

A variable set by compile-time execution can depend on the output of a program that yields a boolean. [@jblow-stream-2020-12-04-more-kompilerkleanup, 0:18:05]

## Dependencies and ordering

Compilation halts at a variable bound to a compile-time result until the value is available. [@jblow-clips-2026-10-03-jonathan-blow-cost-language-features, 0:01:50]

A compile-time call may form a cycle when the procedure body it needs exists only after that call runs. [@jblow-stream-2019-01-29-cbi-compiler-bug-investigation, 0:04:25]

Compile-time execution can stall when it meets a dynamic type. [@jblow-stream-2023-01-31-compilermans, 1:41:34]

Compile-time execution runs concurrently with compiling; when it is the slower part, it lengthens the total compile time. [@jblow-stream-2020-06-22-metaprogramming-soa-stuff, 0:25:44]

Results of compile-time bytecode execution, such as computed values and metaprogrammed procedures, are inserted back into the source before compilation resumes. [@compiler-options-memory-2026-11-19-learning-jai-programming-episode-2, 0:30:59]

Compile-time execution has no limit on the code it may run. [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 5:32:26]

Language semantics are meant to exclude results that compile-time execution could not deliver dependably. [@jblow-stream-2026-06-18-compilerrrrr, 0:16:19]

## Errors

### Crashes

Calling a compile-time procedure during runtime causes a panic that the compiler reports. [@jblow-stream-2019-09-04-4th-compily-compiler-programming-xkf9n3f5lby, 3:35:44]

A crash inside compile-time execution may be reported as occurring within a named workspace. [@valigo-2024-12-28-epic-metaprogramming-maybe-wrapping-it-up, 3:12:33]

The compiler can print a stack trace for a crash that happens during compile-time execution. [@jblow-stream-2021-03-25-crank-session-lets-make-bytecode-debugger, 3:53:30]

For such a crash, the reported stack trace may cover the user's code instead of the compiler's own frames. [@jblow-stream-2021-03-25-crank-session-lets-make-bytecode-debugger, 4:12:12]

A failed assertion during compile-time execution may leave the compiler in an endless loop while it reports the bug. [@jblow-stream-2021-03-21-compiler-bug-fixprovement, 0:14:56]

### Other errors

If a value that compile-time execution should fill is left unfilled, the compiler reports an error. [@wookash-podcast-2026-01-24-jonathan-blow-sips-golden-monkey-talks, 1:44:34]

Compile-time checks can report error messages when they fail. [@reddit-2020-08-19-nonnull-pointers-g23vqc9]

## Build and directives

Compile-time execution can implement build logic in place of a make file. [@wookash-podcast-2026-01-24-jonathan-blow-sips-golden-monkey-talks, 1:34:08]

Text substitution at compile time is not a feature of the language. [@jblow-2017-02-07-compiler-debugging-x64-stuff-implicit-cast, 2:41:37]

The directive `running at compile time` is absent from the language. [@jblow-stream-2021-10-05-compiler-go-brrrrrrrr, 2:02:30]

Code and files consumed while `#run` is processed may be included in the executable. [@jblow-2022-12-21-programming-language-q-december-2022, 0:04:30]
