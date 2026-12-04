# Directives and notes

The `#` directives (`#run`, `#insert`, `#if`, `#import`, `#load` and others) and `@` notes.

## Compile-time execution

`#run` executes code during compilation. [@valigo-2026-05-19-world-not-ready-jai, 0:11:34]

A `#run` function can return a type at compile time. [@valigo-2026-06-16-power-simplicity-jai, 0:34:17]

A `#run` procedure cannot access a variable in an enclosing stack frame because closures are unsupported. [@valigo-2026-05-19-world-not-ready-jai, 0:25:22]

A `run` expression can return a value that is assigned at compile time. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 0:44:41]

A `run` block executes when the compiler compiles the function that contains it. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 4:05:19]

A `run` directive executes code at compile time without necessarily inserting code. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 0:44:36]

`#run.host` executes code in the host shadow workspace during cross-compilation. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:15:11]

During cross-compilation, a run in the target workspace without `#run.host` has restricted capabilities and can fail on operations that interact with the environment. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:16:11]

`run return foo` can run without `#run.host` because it does not interact with the environment. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:16:14]

A `#run` directive inside a macro definition does not execute while the macro is being defined. [@jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re, 3:27:55]

A procedure must compile before it runs, so a compile error while compiling the procedure can occur before its intended error message runs. [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 0:51:56]

Run directives can produce a circular dependency error if each waits for the other to insert names. [@jblow-2020-12-06-q-programming-language-beta-users, 1:28:40]

The compiler uses dependencies to determine when run directives execute. [@jblow-stream-2019-01-29-compiler-work, 1:53:47]

`#attempt_run` adds stalled stallable run directives back into the code. [@jblow-stream-2021-03-22-compiler-fixins, 4:00:43]

## Conditional compilation

`#if` selects code based on compile-time conditions such as the operating system. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 1:16:00]

A `#if` condition can test whether `OS` equals an operating-system enum value. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 5:00:01]

A `#if` condition can test whether `OS` equals either of two operating-system enum values using `||`. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 5:00:29]

A `static if` branch is not a lexical scope and can insert declarations into its outer scope by default. [@jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen, 2:20:28]

Code inside a `static if` must parse correctly, but it does not have to type-check correctly. [@jblow-stream-2019-01-29-compiler-work-using-improvements, 1:40:48]

A procedure named in a call inside a `static if` does not have to exist. [@jblow-stream-2019-01-29-compiler-work-using-improvements, 1:41:02]

## Code insertion

`#insert` inserts a code value into the program. [@valigo-2026-05-19-world-not-ready-jai, 0:08:48]

A string literal passed to `#insert` is parsed as code and must be syntactically valid before insertion. [@valigo-2026-05-19-world-not-ready-jai, 0:09:48]

Code supplied to `#insert` is type checked when it is inserted. [@valigo-2026-05-19-world-not-ready-jai, 0:09:03]

`#insert` can insert the result of compile-time execution into the target program. [@valigo-2026-05-19-world-not-ready-jai, 0:15:24]

The compiler rejects an attempt to insert a non-constant value. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:36:15]

## Imports and loading

A module imported with `#import` has type `Type`. [@reddit-2022-08-19-some-new-questions-about-jai-ikxsnux]

A module can be assigned to a constant name, which namespaces access to its members. [@valigo-2026-05-19-world-not-ready-jai, 0:05:14]

A procedure used by a caller can be placed in another file included with `#load`. [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:07:42]

A name-mapping expression for `#load` or `#import` must be a procedure with exactly one argument and exactly one return value. [@jblow-2018-05-27-serious-lambda-refactor-part-2, 0:15:45]

## Notes

Jai notes are text strings introduced with `@`. [@reddit-2023-02-10-transcript-december-2022-qa-j7ybr10]

A struct member annotated with `@NoSerialize` is excluded from serialization and deserialization. [@gist-lbp-serialization-jai-179bc2b9de]
