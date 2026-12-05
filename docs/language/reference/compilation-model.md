# Compilation model and the default metaprogram

Compilation order, units, phases and the default metaprogram.

## Compilation stages

The compiler's stages include lexical analysis, parsing, type checking, sizing, and a message pipe, followed by bytecode generation, compile-time execution, and a machine code layer. [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature-bumxq9akfg, 0:48:30]

Even without a user metaprogram, compilation still sends messages to a metaprogram as it runs through its stages. [@jblow-stream-2020-12-03-las-vegas-hotel-room-compiler-programming, 0:11:17]

Compilation is pipelined wherever possible, so a run directive may be compiled or executed before a metaprogram has received the type-checked message. [@jblow-stream-2021-03-21-compiler-programming, 4:17:32]

## Compilation units

The compiler groups its work into compilation units, and the unit size balances small units against the cost of managing many of them. [@jblow-2020-03-30-discussion-making-programming-language-parsers, 1:45:28]

A unit moves forward through the compiler stages in sequence and never returns to an earlier stage. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 2:25:01]

When the last stage completes, the unit's output is written to a `.o` file. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 2:25:01]

A custom compilation command is scoped to the single file that contains it. [@valigo-2025-10-19-test-runner-from-scratch-advanced, 0:54:32]

When each source file is its own unit, object files alone can keep procedures from being made polymorphic. [@jblow-2018-01-06-status-update-january-2018, 0:14:13]

## Compilation order

Declarations may appear in any sequence, and a program need not follow a fixed compilation order; functions are compiled out of order, each advancing through the compiler pipeline at its own pace. [@wookash-podcast-2025-02-08-raphael-luba-jai-compiler-internals, 1:03:54] [@jblow-stream-2019-01-29-big-compiler-refactor-xldkdwrwuym, 0:17:07]

The compiler locates a module before it compiles that module. [@tsoding-daily-2022-01-25-why-include-files-only-once, 0:30:42]

An undeclared identifier cannot be reported reliably until every file has been processed, because a declaration in global scope may supply the name. [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 0:52:36]

### Lazy compilation

When lazy compilation is enabled, code can appear to compile and still fail when an example uses it. [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him, 1:42:43]

## Rebuilds and separate compilation

Every build starts from scratch, and all code is compiled together. [@valentin-ignatev-2026-04-16-ai-jai-future-programming, 0:23:31] [@jblow-stream-2019-01-29-libraries-discussion, 0:40:38]

The standard library is recompiled on every compile. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 2:52:44]

Separate compilation is not the mode the compiler uses by default, but users can set it up through a metaprogram. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4, 1:00:13]

## Compile-time execution

Metaprogram compilation can call libraries and APIs, including those for reading files and for networking. [@reddit-2026-07-14-there-video-that-deep-dives-into-oxgdoze]

For a metaprogram that does only modest work, compilation is estimated to run 15 to 20 percent slower. [@jblow-2018-01-06-q-enum-flags-unions-anonymous-structs, 0:40:19]

When compile-time execution crashes, the stack trace lists only procedure heads. [@jblow-stream-2021-05-15-bugsnax-from-mailbag, 2:50:04]

### Runtime compilation

Compiling code at runtime requires that the compiler be shipped with the program. [@reddit-2024-12-12-we-got-comp-time-what-about-m1nl3wy]

Generated source can be saved to disk and then passed to the compiler by a program, provided the compiler may be distributed without restriction. [@reddit-2024-12-12-we-got-comp-time-what-about-m1nl3wy]

## The default metaprogram

### Startup

When the compiler binary starts, it loads the default metaprogram, a user-space program that users can replace at compile time. [@jblow-clips-2026-10-02-how-jai-runs-code-compile-time, 0:01:49] [@jblow-stream-2021-04-16-default-metaparty, 0:31:53]

The compiler runs the default metaprogram underneath all compilation. [@jblow-stream-2021-04-17-do-things-document-ship, 1:12:59]

At startup, the default metaprogram compiles the first workspace. [@jblow-stream-2021-04-17-do-things-document-ship, 1:16:01]

The default metaprogram performs the initial call to `set_working_directory()`. [@jblow-stream-2021-04-17-do-things-document-ship, 1:40:42]

When the default metaprogram sits outside the modules folder, the command line must name the folder that holds it. [@jblow-stream-2021-04-17-do-things-document-ship, 1:25:02]

When a program supplies no metaprogram of its own, the default metaprogram compiles it. [@jblow-stream-2021-04-16-default-metaparty, 0:31:36]

The default metaprogram assigns the executable's name and path, and a metaprogram layered on top receives those values. [@jblow-stream-2021-04-16-default-metaparty, 2:37:32]

### Options

The default metaprogram processes command-line options and acts as the compiler's controlling program. [@lambdaconf-2025-07-09-jonathan-blow-jai-demo-design-explanation, 0:11:30]

The `default` module contains the command's help text and maps command-line flags onto the build settings the compiler uses. [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:10:22]

With the `release` option, the default metaprogram turns on optimizations. [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:20:42]

The compiler executable recognizes a smaller set of options than the default metaprogram does. [@jblow-2022-12-21-programming-language-q-december-2022, 1:11:40]

The default metaprogram accepts additional options, and a custom metaprogram can replace it. [@jblow-2022-12-21-programming-language-q-december-2022, 1:11:40]

### Messages

A separate message mechanism delivers messages to the default metaprogram. [@jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon, 4:15:44]

### Checks

The default metaprogram can also warn when a print command is not given a default argument. [@jblow-stream-2021-03-22-rescuing-sidney-coleman-from-purgatory-3, 3:31:05]
