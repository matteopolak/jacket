# Compile-time execution

Running code at compile time: what can run, what it can touch and what it returns.

## Overview

Compile-time execution runs Jai code while the compiler is building the program. Every piece of code is meant to be runnable during compilation as well as when the program runs. The steps a procedure takes at compile time match its steps at runtime. Compile-time code can produce output before the program has a runtime entry point. Compile-time execution is fully general in a systems programming environment. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 4:12:20] [@jblow-stream-2020-06-22-game-programming-animation-related-stuff-7, 1:56:50] [@jblow-2016-03-04-demo-code-modification, 0:03:10] [@tsoding-daily-2024-12-10-jai-ready-production, 0:32:36] [@software-unscripted-2025-11-15-jonathan-blow-programming-language-design, 0:14:34]

## Forms of compile-time execution

Compile-time execution takes one of two forms. One is a metaprogram outside the program, which executes alongside the compiler's work. The other is code inside the program whose result is bound to a value that the compiler uses. Because the compiler runs compile-time execution alongside its own work, when compile-time execution is the slower part it lengthens the total compile time. Results computed at compile time, including procedures produced by metaprogramming, are inserted back into the program text before compilation proceeds. [@lambdaconf-2025-07-09-jonathan-blow-jai-demo-design-explanation, 0:45:18] [@jblow-stream-2020-06-22-metaprogramming-soa-stuff, 0:25:44] [@compiler-options-memory-2026-11-19-learning-jai-programming-episode-2, 0:30:59]

### Variables bound by compile-time execution

A variable defined through compile-time execution can depend on a program that yields a Boolean. Compilation cannot continue past such a variable until its value is known. [@jblow-stream-2020-12-04-more-kompilerkleanup, 0:18:05] [@lambdaconf-2025-07-09-jonathan-blow-jai-demo-design-explanation, 0:45:37]

## Execution model

Compile-time code runs on a bytecode interpreter inside the compiler, which interprets the intermediate representation and executes those instructions directly rather than running the code it compiles for the target. Compile-time execution is therefore not native code, and it is harder to debug than native code. [@jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen, 1:03:47] [@jblow-2020-03-30-q-making-programming-language-parsers-etc, 0:28:48] [@jblow-2020-03-30-q-making-programming-language-parsers-etc, 0:28:03] [@jblow-2017-02-04-q-after-compiler-debugging, 0:15:38] [@jblow-stream-2026-01-27-compilersgiving, 1:47:35]

### Calling convention

Compile-time execution uses the Jai calling convention. It relies on ordinary code and not on compiler internals. [@raphael-luba-2025-07-30-smashing-bugs-compiler, 2:35:37] [@jblow-stream-2022-01-01-making-value-people, 2:21:33] [@jblow-stream-2021-10-05-compiler-go-brrrrrrrr, 2:23:50] [@jblow-stream-2023-08-21-compiler, 1:48:16]

## Evaluation of expressions

By default, the compiler evaluates expressions during compilation. An expression free of side effects and independent of runtime inputs may be computed by the compiler, with its result placed in the program. Conditions resolved during compilation have no runtime cost. The example below shows a call to `factorial(5)` that is evaluated before the linker runs. [@hn-2022-11-23-porting-58k-lines-d-c-jai-33722903] [@tsoding-daily-2021-06-03-what-functions-actually-compile, 1:26:17] [@jblow-stream-2019-01-29-compiler-debugging-simplification-4, 0:32:04] [@wookash-podcast-2026-01-24-jonathan-blow-sips-golden-monkey-talks, 1:25:00]

```jai
factorial(5)
```

## Directives and text substitution

The `running at compile time` directive is not part of the language. There is no built-in way to substitute text at compile time. Code and files read while `#run` is processed may end up in the output binary. [@jblow-stream-2021-10-05-compiler-go-brrrrrrrr, 2:02:30] [@jblow-2017-02-07-compiler-debugging-x64-stuff-implicit-cast, 2:41:37] [@jblow-2022-12-21-programming-language-q-december-2022, 0:04:30]

## Compile-time procedures

A value supplied as a type argument must be fixed during compilation, and a procedure may require that one of its arguments be fixed at compile time. A procedure executed during compilation may produce a type as its result. The same procedure may be invoked during compilation in some modes and during runtime in others, and that does not count as an error. [@jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-1, 2:05:59] [@jblow-2018-02-13-demo-arguments-after-varargs-array-bool, 0:09:38] [@jblow-2017-02-07-compiler-debugging-x64-stuff-implicit-cast, 3:55:37] [@jblow-2017-02-07-compiler-debugging-x64-stuff-implicit-cast, 0:54:44]

### Runtime functions

A runtime function is generated during compilation but executes only at runtime. The body of code given to a compile-time function can be inspected and changed. Generated compile-time procedures are placed in a scope, and the compiler offers no way to choose which scope. A runtime call to a compile-time procedure makes the compiler report a panic. [@software-unscripted-2025-11-15-jonathan-blow-programming-language-design, 0:21:35] [@jblow-stream-2019-09-04-4th-compily-compiler-programming-xkf9n3f5lby, 3:35:44] [@jblow-stream-2023-01-30-new-gameplay-code-stuff-megaspoilers, 1:17:51] [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 2:37:35]

## Values returned from compile-time execution

Values of integer, float, and enum kinds can be returned. A pointer to type information for a struct whose definition is incomplete can be returned. An array returned by compile-time execution is converted back into a syntax tree. Arrays whose elements are C-call procedures cannot be returned, and relative strings are not among the values compile-time execution can return. Compile-time programs accept arrays as input. [@jblow-stream-2021-05-25-editing-text-files-2, 1:03:16] [@jblow-2023-05-15-treemap-viewer-part-7-last, 0:25:08] [@jblow-stream-2023-01-31-compilermans, 2:12:38] [@jblow-stream-2021-05-25-editing-text-files-2, 1:37:00] [@jblow-2017-01-30-compiler-programming-crash-fix, 0:44:00] [@jblow-stream-2021-05-25-editing-text-files-2, 1:09:30]

## Global state and data

The compiler clears all global space whenever it starts a compile-time execution, so state held in globals during compile-time execution is not kept for the runtime program. Data produced by compile-time code may be emitted as static storage that the running program reads. A struct occupies the same number of bytes in compile-time bytecode as in the final binary. [@jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen, 2:24:24] [@jblow-stream-2020-07-23-programming-more-nuggets, 1:47:04] [@unofficial-abner-coimbre-2019-01-11-2-jai-wednesday-workspaces, 1:03:24] [@jblow-2017-02-04-q-after-compiler-debugging, 0:16:49]

## Access to the environment

Arbitrary code runs at compile time unless the compiler is launched in a sandbox. Code can load a DLL and call functions in it during compilation. A procedure brought in by a library directive that uses the no-DLL option cannot be invoked during compilation. [@jblow-2014-10-31-demo-base-language-compile-time-execution, 1:27:35] [@tsoding-daily-2026-06-11-stealing-ideas-from-nixos, 0:50:23] [@valigo-2025-11-10-opengl-bindings-from-scratch-jai, 1:22:08] [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 4:05:53] [@tsoding-daily-2026-04-04-raylib-from-jai, 0:28:17]

## Errors

The compiler reports an error when a value expected from compile-time execution is never filled in. A circular dependency arises when a compile-time call requires a procedure body that exists only after that call has run. Execution at compile time can hang when it reaches a dynamic type. Failed compile-time checks produce error messages. [@wookash-podcast-2026-01-24-jonathan-blow-sips-golden-monkey-talks, 1:44:34] [@jblow-stream-2019-01-29-cbi-compiler-bug-investigation, 0:04:25] [@jblow-stream-2023-01-31-compilermans, 1:41:34] [@reddit-2020-08-19-nonnull-pointers-g23vqc9]

### Crashes

If the compiler crashes during compile-time execution, it can show a trace of the program's own functions rather than of compiler internals. The report can also name the workspace in which the crash occurred. [@jblow-stream-2021-03-25-crank-session-lets-make-bytecode-debugger, 4:12:12] [@jblow-stream-2021-03-25-crank-session-lets-make-bytecode-debugger, 3:53:30] [@valigo-2024-12-28-epic-metaprogramming-maybe-wrapping-it-up, 3:12:33]
