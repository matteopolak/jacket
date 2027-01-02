# Compile-time execution

Compile-time execution runs Jai code while the compiler is building the program.

[The `#run` directive](directives-run.md) has its own page.

## Overview

Every piece of code is meant to be runnable during compilation as well as when the program runs, and the steps a procedure takes at compile time match its steps at runtime. Compile-time code can produce output before the program has a runtime entry point.[1][2][3][4]

## Compilation order

A program does not need a particular compilation order, and its declarations may appear in any sequence. Procedures are compiled out of order, and each one advances through the pipeline at a rate of its own.[5][6]

## Compilation stages

Code passes through lexing and parsing, type checking and sizing, the message pipe, bytecode generation, execution at compile time and machine code generation.[7]

A build compiles the whole program from source, the standard library included.[8][9]

## The default metaprogram

The compiler runs a [metaprogram](metaprogram.md) for every program it compiles. This default metaprogram reads the command-line options, and a program can replace it.[10][11]

Compilation goes through the phases that it reports to a metaprogram whether or not a metaprogram was supplied.[12] Because compilation is pipelined where possible, a metaprogram may not have received the type checked message for a piece of code before that code's `#run` directive has been compiled or executed.[13]

## Compilation modes

Separate compilation is not what the compiler does by default, although a user may set it up through a metaprogram.[14][15]

The code of an imported module is type checked only when something uses it, so an error in unused module code appears when the program first uses that code.[16]

## Forms of compile-time execution

Compile-time execution takes one of two forms. One is a metaprogram outside the program, which executes alongside the compiler's work. The other is code inside the program whose result is bound to a value that the compiler uses. Because the compiler runs compile-time execution alongside its own work, compile-time execution that is the slower part lengthens the total compile time. Results computed at compile time, including procedures produced by metaprogramming, are inserted back into the program text before compilation proceeds.[17][18][19]

### Variables bound by compile-time execution

A declaration can take its value from compile-time execution, and code that needs the value waits until it is known.[20][21]

## Execution model

Compile-time code runs on a bytecode interpreter inside the compiler, which interprets the intermediate representation and executes those instructions directly rather than running the code it compiles for the target. Compile-time execution is therefore not native code, and it is harder to debug than native code.[22][23][24][25][26]

### Calling convention

Procedures run at compile time use the Jai calling convention.[27][28][29][30]

## Evaluation of expressions

The compiler computes an expression that [`#run`](directives-run.md) marks and places the result in the program, and conditions resolved during compilation have no runtime cost. This call to `factorial(5)` is evaluated before the program is linked.[31][32][33][34]

```jai
#run factorial(5);
```

Data that the code computes or reads from files is in the output binary only when the program uses the result, for example as a constant or a global initializer.[35][36][37]

## Compile-time procedures

A value supplied as a type argument must be fixed during compilation, and a procedure may require that one of its arguments be fixed at compile time. A procedure executed during compilation may produce a type as its result. The same procedure may be invoked during compilation in some modes and during runtime in others, and that does not count as an error.[38][39][40][41]

### Inspecting and adding code

The body of code given to a compile-time procedure can be inspected and changed, and code added to the program with `add_build_string` goes to the top level of the program unless a scope is given.[42][43][44] Through a compile-time metaprogram, a procedure can be examined to see whether it refers to external entities.[45] `compiler_get_nodes` on the code of a procedure body returns its expressions as a flat list, procedure calls among them; [syntax trees](../macros/syntax-trees.md) describes the call.[46]

### Procedures built into the compiler

A procedure marked `#compiler` stands for a routine built into the compiler, and a program cannot add new ones.[47] These routines can be called only inside the compiler, so a call at run time to one of them stops the program with an error.[48][42][43][44] Nothing is compiled while the built program runs.[49]

Some compiler procedures, when run during compile-time execution, accept only types that the compiler itself produces. A type that rests on a user-made pointer to type information, where that information does not describe a real type, produces a compiler error when passed to such a procedure.[50][51]

### Generated procedures

Procedures that a metaprogram generates are placed in application scope, which is like global scope except that libraries cannot see it, and not in the file scope of the code that caused them.[52][53]

## Values returned from compile-time execution

Values of integer, float and enum kinds can be returned. Strings, types, structs and arrays can be returned too, and the result is stored in the program as constant data. Arrays whose elements are C-call procedures cannot be returned, and relative strings are not among the values compile-time execution can return. Compile-time programs accept arrays as input.[54][55][56][57][58][59]

## Global state and data

Changes that compile-time code, a `#run` included, makes to global variables are not carried into the built program.[60][61][62][63][64] Data produced by compile-time code may be emitted as static storage that the running program reads, and a struct occupies the same number of bytes in compile-time bytecode as in the final binary.[60][61][62][63]

## Access to the environment

Arbitrary code can run at compile time, so only a sandbox around the compiler limits what a build does. Code can load a DLL and call procedures in it during compilation, but a procedure brought in by `#library,no_dll` cannot be invoked then.[65][66][67][68][69]

## Errors

The compiler reports an error when a value expected from compile-time execution is never filled in. A circular dependency arises when a compile-time call requires a procedure body that exists only after that call has run.[70][71]

An undeclared identifier can be reported only after every file has been compiled, because a later file can still declare the name at global scope.[72]

A `print` or `format` call whose number of arguments does not match the `%` signs of its format string is reported at compile time.[73][74][75]

### Crashes

If the compiler crashes during compile-time execution, it can show a trace of the program's own procedures rather than of compiler internals. The report can also name the workspace in which the crash occurred.[76][77][78]

## Extensions

[Metaprogram extensions](../extensions/metaprogram-extensions.md): starting a build.

[1]: @jblow-stream-2020-06-22-programming-discussion-making-programming 4:12:20
[2]: @jblow-stream-2020-06-22-game-programming-animation-related-stuff-7 1:56:50
[3]: @jblow-2016-03-04-demo-code-modification 0:03:10
[4]: @tsoding-daily-2024-12-10-jai-ready-production 0:32:36
[5]: @jblow-stream-2019-01-29-big-compiler-refactor-xldkdwrwuym 0:17:07
[6]: @wookash-podcast-2025-02-08-raphael-luba-jai-compiler-internals 1:03:54
[7]: @jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature-bumxq9akfg 0:48:30
[8]: @jblow-stream-2019-01-29-libraries-discussion 0:40:38
[9]: @valigo-2025-11-23-opengl-work-will-continue-until-morale 2:52:44
[10]: @jblow-clips-2026-10-02-how-jai-runs-code-compile-time 0:01:49
[11]: @jblow-stream-2021-04-17-do-things-document-ship 1:12:59
[12]: @jblow-stream-2020-12-03-las-vegas-hotel-room-compiler-programming 0:11:17
[13]: @jblow-stream-2021-03-21-compiler-programming 4:17:32
[14]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4 1:00:13
[15]: @jblow-2018-01-06-status-update-january-2018 0:14:13
[16]: @jblow-stream-2021-07-31-harvey-dent-can-we-trust-him 1:42:43
[17]: @lambdaconf-2025-07-09-jonathan-blow-jai-demo-design-explanation 0:45:18
[18]: @jblow-stream-2020-06-22-metaprogramming-soa-stuff 0:25:44
[19]: @compiler-options-memory-2026-11-19-learning-jai-programming-episode-2 0:30:59
[20]: @jblow-stream-2020-12-04-more-kompilerkleanup 0:18:05
[21]: @lambdaconf-2025-07-09-jonathan-blow-jai-demo-design-explanation 0:45:37
[22]: @jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen 1:03:47
[23]: @jblow-2020-03-30-q-making-programming-language-parsers-etc 0:28:48
[24]: @jblow-2020-03-30-q-making-programming-language-parsers-etc 0:28:03
[25]: @jblow-2017-02-04-q-after-compiler-debugging 0:15:38
[26]: @jblow-stream-2026-01-27-compilersgiving 1:47:35
[27]: @raphael-luba-2025-07-30-smashing-bugs-compiler 2:35:37
[28]: @jblow-stream-2022-01-01-making-value-people 2:21:33
[29]: @jblow-stream-2021-10-05-compiler-go-brrrrrrrr 2:23:50
[30]: @jblow-stream-2023-08-21-compiler 1:48:16
[31]: @hn-2022-11-23-porting-58k-lines-d-c-jai-33722903
[32]: @tsoding-daily-2021-06-03-what-functions-actually-compile 1:26:17
[33]: @jblow-stream-2019-01-29-compiler-debugging-simplification-4 0:32:04
[34]: @wookash-podcast-2026-01-24-jonathan-blow-sips-golden-monkey-talks 1:25:00
[35]: @jblow-stream-2021-10-05-compiler-go-brrrrrrrr 2:02:30
[36]: @jblow-2017-02-07-compiler-debugging-x64-stuff-implicit-cast 2:41:37
[37]: @jblow-2022-12-21-programming-language-q-december-2022 0:04:30
[38]: @jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-1 2:05:59
[39]: @jblow-2018-02-13-demo-arguments-after-varargs-array-bool 0:09:38
[40]: @jblow-2017-02-07-compiler-debugging-x64-stuff-implicit-cast 3:55:37
[41]: @jblow-2017-02-07-compiler-debugging-x64-stuff-implicit-cast 0:54:44
[42]: @jblow-stream-2019-09-04-4th-compily-compiler-programming-xkf9n3f5lby 3:35:44
[43]: @jblow-stream-2023-01-30-new-gameplay-code-stuff-megaspoilers 1:17:51
[44]: @jblow-2017-01-31-game-engine-programming-console-commands-cool 2:37:35
[45]: @jblow-stream-2019-01-29-demo-constructors-destructors 1:57:15
[46]: @valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as 3:05:41
[47]: @jblow-stream-2021-03-22-compiler-fixins 0:59:25
[48]: @jblow-stream-2021-03-22-metaprogram-stuff 1:28:45
[49]: @jblow-2018-01-13-libraries-discussion 1:06:20
[50]: @jblow-stream-2023-02-18-compiler-q-people 0:32:46
[51]: @jblow-stream-2023-02-18-compiler-q-people 0:32:54
[52]: @jblow-stream-2020-06-22-metaprogramming-soa-stuff 3:07:49
[53]: @jblow-stream-2020-06-22-metaprogramming-soa-stuff 3:08:17
[54]: @jblow-stream-2021-05-25-editing-text-files-2 1:03:16
[55]: @jblow-2023-05-15-treemap-viewer-part-7-last 0:25:08
[56]: @jblow-stream-2023-01-31-compilermans 2:12:38
[57]: @jblow-stream-2021-05-25-editing-text-files-2 1:37:00
[58]: @jblow-2017-01-30-compiler-programming-crash-fix 0:44:00
[59]: @jblow-stream-2021-05-25-editing-text-files-2 1:09:30
[60]: @jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen 2:24:24
[61]: @jblow-stream-2020-07-23-programming-more-nuggets 1:47:04
[62]: @unofficial-abner-coimbre-2019-01-11-2-jai-wednesday-workspaces 1:03:24
[63]: @jblow-2017-02-04-q-after-compiler-debugging 0:16:49
[64]: @jblow-stream-2019-01-29-compiler-debugging-simplification-7 0:42:42
[65]: @jblow-2014-10-31-demo-base-language-compile-time-execution 1:27:35
[66]: @tsoding-daily-2026-06-11-stealing-ideas-from-nixos 0:50:23
[67]: @valigo-2025-11-10-opengl-bindings-from-scratch-jai 1:22:08
[68]: @karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live 4:05:53
[69]: @tsoding-daily-2026-04-04-raylib-from-jai 0:28:17
[70]: @wookash-podcast-2026-01-24-jonathan-blow-sips-golden-monkey-talks 1:44:34
[71]: @jblow-stream-2019-01-29-cbi-compiler-bug-investigation 0:04:25
[72]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 0:52:36
[73]: @jblow-stream-2021-05-15-bugsnax-from-mailbag 1:13:36
[74]: @jblow-stream-2021-09-16-value 2:16:58
[75]: @tsoding-daily-2026-02-28-library-so-bad-they-created-language 1:05:17
[76]: @jblow-stream-2021-03-25-crank-session-lets-make-bytecode-debugger 4:12:12
[77]: @jblow-stream-2021-03-25-crank-session-lets-make-bytecode-debugger 3:53:30
[78]: @valigo-2024-12-28-epic-metaprogramming-maybe-wrapping-it-up 3:12:33
