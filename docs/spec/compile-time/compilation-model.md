# Compilation model and the default metaprogram

Compilation order, units, phases and the default metaprogram.

## Compilation order

A program does not need a particular compilation order, and its declarations may appear in any sequence. Functions are compiled out of order, and each one advances through the pipeline at a rate of its own.[1][2]

## Compilation stages

Code passes through lexing and parsing, type checking and sizing, the message pipe, bytecode generation, execution at compile time and machine code generation.[3][4]

## The default metaprogram

The compiler runs a metaprogram for every program it compiles. This default metaprogram reads the command-line options, and a program can replace it.[5][6]

## Metaprogram messages

The stages send messages to a metaprogram, whether or not a metaprogram has been supplied. Messages reach the default metaprogram through a distinct message mechanism. Because compilation is pipelined where possible, a metaprogram may not have received the type-checked message for a piece of code before that code's run directive has been compiled or executed.[7][8][9]

## Compilation modes

Separate compilation is not what the compiler does by default. A user may set it up through a metaprogram.[10][11]

The code of an imported module is type checked only when something uses it, so an error in unused module code appears when the program first uses that code. The `-no_dce` option checks all of it.[12]

A build compiles the whole program from source, the standard library included, unless a cache is given with `-cache`.[13][14]

## Errors and warnings

An undeclared identifier can be reported only after every file has been compiled, because a later file can still declare the name at global scope.[15]

The compiler warns about a `print` or `format` call that passes too few arguments.[16]

## Extensions

[Metaprogram extensions](../extensions/metaprogram-extensions.md): starting a build.

[1]: @jblow-stream-2019-01-29-big-compiler-refactor-xldkdwrwuym 0:17:07
[2]: @wookash-podcast-2025-02-08-raphael-luba-jai-compiler-internals 1:03:54
[3]: @jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature-bumxq9akfg 0:48:30
[4]: @jblow-stream-2020-06-22-programming-discussion-making-programming 2:25:01
[5]: @jblow-clips-2026-10-02-how-jai-runs-code-compile-time 0:01:49
[6]: @jblow-stream-2021-04-17-do-things-document-ship 1:12:59
[7]: @jblow-stream-2020-12-03-las-vegas-hotel-room-compiler-programming 0:11:17
[8]: @jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon 4:15:44
[9]: @jblow-stream-2021-03-21-compiler-programming 4:17:32
[10]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4 1:00:13
[11]: @jblow-2018-01-06-status-update-january-2018 0:14:13
[12]: @jblow-stream-2021-07-31-harvey-dent-can-we-trust-him 1:42:43
[13]: @jblow-stream-2019-01-29-libraries-discussion 0:40:38
[14]: @valigo-2025-11-23-opengl-work-will-continue-until-morale 2:52:44
[15]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 0:52:36
[16]: @jblow-stream-2021-05-15-bugsnax-from-mailbag 1:13:36
