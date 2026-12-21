# Compilation model and the default metaprogram

Compilation order, units, phases and the default metaprogram.

## Compilation order

A program does not need a particular compilation order, and its declarations may appear in any sequence. Functions are compiled out of order, and each one advances through the pipeline at a rate of its own.[1][2]

## Compilation units and stages

The compiler divides its work among compilation units, each sized to balance small units against the cost of managing a large number of them. Ahead of compiling a module, the compiler performs a lookup for that module.[3][4]

The compiler runs lexical analysis and parsing first, then type checking and sizing, then a message pipe, bytecode generation, execution at compile time, and the machine code layer. Each unit passes through these stages in sequence without backtracking, and it ends by producing a `.o` object file.[5][6]

## The default metaprogram

When the compiler binary starts, it loads the default metaprogram, a user-space program that can be swapped for another one. At startup, the default metaprogram compiles the first workspace, and it runs underneath all compilation at all times. A program that does not supply its own metaprogram is compiled with the default metaprogram.[7][8][9][10]

The default metaprogram may be superseded during a compile. The default metaprogram performs the initial `set_working_directory()` call. It assigns the executable's name and path, and any metaprogram layered over it receives those values. If the default metaprogram sits outside the modules folder, its folder must be given on the command line.[11][12][13][14]

## Metaprogram messages

The stages send messages to a metaprogram, whether or not a metaprogram has been supplied. Messages reach the default metaprogram through a distinct message mechanism. Because compilation is pipelined where possible, a metaprogram may not have received the type-checked message for a piece of code before that code's run directive has been compiled or executed.[15][16][17]

## Default metaprogram options

The default metaprogram takes charge of command-line options and acts as the compiler's control program. It holds the help text for the compiler command and turns the command-line options into the build settings the compiler uses. The compiler executable recognizes a smaller set of options than the default metaprogram does, and the default metaprogram accepts the additional options. Setting the `release` option enables optimizations, and the default metaprogram is what reads that option.[18][19][20][21]

## Compilation modes

Separate compilation is not what the compiler does by default. A user may set it up through a metaprogram. Compiling one file per unit can stop procedures from being made polymorphic when only their object files exist.[22][23]

When lazy compilation is switched on, code that seems to compile can later break once something uses it. A failure of this kind appears at the point of use, not at compilation.[24]

Pressing the build key starts a compile of all of a program's code at once, and every build recompiles everything from scratch. The standard library is recompiled on each compile too.[25][26]

## Errors and warnings

Reporting an undeclared identifier is not reliable until every file has been compiled. The reason is that a name can be introduced at global scope.[27]

The default metaprogram checks for a call to `format` that passes too few arguments. It can additionally issue a warning for print calls that omit a default argument.[28][29]

[1]: @jblow-stream-2019-01-29-big-compiler-refactor-xldkdwrwuym 0:17:07
[2]: @wookash-podcast-2025-02-08-raphael-luba-jai-compiler-internals 1:03:54
[3]: @jblow-2020-03-30-discussion-making-programming-language-parsers 1:45:28
[4]: @tsoding-daily-2022-01-25-why-include-files-only-once 0:30:42
[5]: @jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature-bumxq9akfg 0:48:30
[6]: @jblow-stream-2020-06-22-programming-discussion-making-programming 2:25:01
[7]: @jblow-clips-2026-10-02-how-jai-runs-code-compile-time 0:01:49
[8]: @jblow-stream-2021-04-17-do-things-document-ship 1:16:01
[9]: @jblow-stream-2021-04-17-do-things-document-ship 1:12:59
[10]: @jblow-stream-2021-04-16-default-metaparty 0:31:36
[11]: @jblow-stream-2021-04-16-default-metaparty 0:31:53
[12]: @jblow-stream-2021-04-17-do-things-document-ship 1:40:42
[13]: @jblow-stream-2021-04-16-default-metaparty 2:37:32
[14]: @jblow-stream-2021-04-17-do-things-document-ship 1:25:02
[15]: @jblow-stream-2020-12-03-las-vegas-hotel-room-compiler-programming 0:11:17
[16]: @jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon 4:15:44
[17]: @jblow-stream-2021-03-21-compiler-programming 4:17:32
[18]: @lambdaconf-2025-07-09-jonathan-blow-jai-demo-design-explanation 0:11:30
[19]: @writing-my-first-2026-11-18-learning-jai-programming-episode-1 1:10:22
[20]: @jblow-2022-12-21-programming-language-q-december-2022 1:11:40
[21]: @writing-my-first-2026-11-18-learning-jai-programming-episode-1 1:20:42
[22]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4 1:00:13
[23]: @jblow-2018-01-06-status-update-january-2018 0:14:13
[24]: @jblow-stream-2021-07-31-harvey-dent-can-we-trust-him 1:42:43
[25]: @jblow-stream-2019-01-29-libraries-discussion 0:40:38
[26]: @valigo-2025-11-23-opengl-work-will-continue-until-morale 2:52:44
[27]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 0:52:36
[28]: @jblow-stream-2021-05-15-bugsnax-from-mailbag 1:13:36
[29]: @jblow-stream-rescuing-sidney-coleman-from-purgatory-3 3:31:05
