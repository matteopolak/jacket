# The metaprogram

Metaprograms, plugins, the `Compiler` module interface and test runners.

## Metaprograms

Metaprograms execute while a build is in progress, and each one tells the compiler how to build the remainder of the code. A metaprogram exists only during compilation and is not executed when the built program runs. The metaprogram that organizes compilation is itself written in Jai. [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:20:21] [@nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language, 0:30:01] [@jblow-stream-2021-12-10-documenting-continued, 0:36:19] [@jblow-stream-2019-01-29-compiler-refactoring, 1:46:21]

Metaprogramming is a fundamental feature of the language. Metaprograms, ordinary programs, and scripts for the compiler are written in the same language, and such scripts can produce native executables. An ordinary program can perform every operation a metaprogram performs. Metaprogramming is available as a separate stage and in inline form. [@reddit-2024-12-11-we-got-comp-time-what-about-m1lp4x8] [@jblow-stream-2021-11-22-if-jackass, 0:46:53] [@jblow-stream-2021-11-22-if-jackass, 0:46:38] [@valigo-2025-01-01-creating-performance-enhancing-tooling-gamers, 0:30:19] [@tsoding-daily-2026-06-13-ctags-vs-etags, 0:25:13]

## Selecting a metaprogram

Compiling an ordinary source file from the command line runs no metaprogram by default. A command-line option replaces the default metaprogram with another one. [@jblow-2020-12-06-q-programming-language-users, 0:19:03] [@jblow-stream-2021-04-16-default-metaparty, 2:47:22]

## The `#compiler` directive

A procedure declaration may carry the `#compiler` directive. The example shows `#compiler` applied to a procedure that takes one `string` parameter and is marked `#no_context`. [@jblow-stream-2022-07-07-bananas-resurrections, 2:58:15]

```jai
write_string :: (s: string) #no_context #compiler (
```

## Compile-time execution

A metaprogram runs inside the compiler during the build and can control that build. Its code is carried out by a bytecode engine instead of as native code. At present the compiler interprets this bytecode, which makes execution substantially slower, so metaprograms run more slowly than the compiler itself. Compile-time execution is possible at nearly every point in a program. [@jblow-clips-2026-10-11-jais-goal-1-million-lines-per, 0:13:49] [@jblow-clips-2026-10-11-jais-goal-1-million-lines-per, 0:18:16] [@jblow-stream-2020-01-07-metaprogramming-stuff-2, 3:37:25] [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 1:21:45] [@reddit-2026-03-28-best-language-learn-prior-jai-ocvqsf3] [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 0:19:06]

A metaprogram runs on a separate thread while the compiler processes the remaining code. A metaprogram that keeps one processor core fully busy can form a bottleneck for compilation. At most one `#run` is executing at any moment. Metaprogram results are never cached by the compiler backend. [@jblow-stream-2020-07-23-programming-night-time-compiler-programming, 0:18:55] [@jblow-stream-2020-07-23-programming-night-time-compiler-programming, 0:19:04] [@jblow-stream-2019-01-29-compiler-work, 2:51:46] [@jblow-stream-2021-03-21-compiler-attacc-bacc-end-3, 0:19:15]

## Compiler messages

The compiler starts a metaprogram that organizes compilation and can change the program under compilation. Metaprograms can observe compiler events, such as a file being loaded and a procedure declaration being type checked. They can also observe items in dependency order while dependencies are being resolved. [@jblow-stream-2019-01-29-compiler-demo-small-features-improvements, 0:17:55] [@gamelab-conference-2018-07-13-gamelab2018-jon-blows-design-decisions-creating, 0:35:54] [@jblow-stream-2019-09-04-compiler-restructuration, 0:29:45]

A user-space program, written by the user, receives these messages from the compiler. Each declaration is sent into the user program, and the pipeline holds it there until the user program has finished with it. The metaprogram is handed a complete message, which holds the newest compiler state officially accessible to it. Messaging inside the compiler runs in parallel. [@jblow-2017-07-27-compiler-debugging-message-phase-loop, 0:50:34] [@jblow-clips-2026-10-02-how-jai-runs-code-compile-time, 0:05:10] [@jblow-2023-01-29-programming-language-q-january-2023, 0:32:20] [@jblow-stream-2021-09-16-value, 0:55:05]

## Metaprogram data

The code a metaprogram sees is a syntax tree, and that tree carries type information. Its data is strongly typed rather than Lisp-style macro data. Each piece of code information arrives as a defined struct whose members include the declaration type, the bound expression, and the syntactic modifiers. [@jblow-stream-2023-01-30-new-gameplay-code-stuff-megaspoilers, 1:18:16] [@wookash-podcast-2026-01-24-jonathan-blow-sips-golden-monkey-talks, 2:16:32] [@jblow-clips-2026-09-08-jonathan-blow-who-controls-open-source, 0:15:10]

Source comments are not passed to metaprograms, and the compiler's intermediate representation is not currently available to them. Data a metaprogram generates is produced at compile time and combined with the program as an additional file. [@jblow-stream-2021-07-21-discussion-about-notes, 2:40:29] [@jblow-stream-2021-03-22-making-gains, 0:19:32] [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 1:42:15]

## Capabilities

### Inspecting code

A metaprogram can inspect the code of the program. A function is usually inspected from outside, since the compiler can build it and then act on the output. A metaprogram can also gather information from a whole program that other statically typed languages usually reach only through compiler extensions. A metaprogram can detect implicit dereferences. Checking a procedure's return values requires parsing the procedure, which a metaprogram can do. [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 0:54:57] [@jblow-stream-2019-01-29-compiler-profilin, 1:54:56] [@jblow-stream-2024-11-06-compiler-q-september-2024, 2:28:23] [@jblow-2020-01-15-compiler-livestream-using-metaprogramming-scan, 0:36:13] [@valigo-2025-02-12-jai-enterprizzze-xml-opengl-edition-part, 2:49:18] [@valigo-2025-10-22-advanced-jai-metaprogramming, 0:12:22]

### Generating code

A metaprogram can declare variables and fill in placeholders with data produced at compile time. It can generate a struct that another function references before the struct exists. It can also read information about the code it generates. [@jblow-clips-2026-09-17-jonathan-blow-running-code-compile-time, 0:16:20] [@wookash-podcast-2025-02-08-raphael-luba-jai-compiler-internals, 0:00:19] [@jblow-stream-2020-01-07-chill-game-programming, 1:54:21] [@tsoding-daily-2024-04-20-esoteric-language-development-tula-ep-02, 1:05:43]

### Modifying code

A metaprogram can modify existing code and alter an entire program. Code can be examined and altered before compilation reaches it. Code can work on the abstract syntax tree during compilation, and that work is type-safe with compile-time guarantees. [@jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer, 3:52:51] [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 1:37:03] [@reddit-2026-11-11-sell-me-jai-19shdn16etepx] [@valigo-2024-12-28-epic-metaprogramming-maybe-wrapping-it-up, 2:12:07] [@valigo-2024-12-28-epic-metaprogramming-maybe-wrapping-it-up, 2:12:23]

While compiling, a metaprogram can execute code that handles types and target code. A metaprogram can list the files in a folder and add generated code to the build. Arbitrary code can be passed to functions and injected into a program while the executable is built. Only code that already type-checks can be modified by a metaprogram. [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 2:23:30] [@david-styrbjorn-2025-08-15-small-metaprogramming-experiment, 0:05:38] [@jblow-stream-2021-03-21-morning-compiler-programming, 1:14:02] [@reddit-2025-05-16-why-dont-jai-users-share-their-msn1uew]

### Checking code

A metaprogram can require that selected kinds of declarations are immutable, which enforces a house style. It can confirm that a procedure refers to nothing outside itself. It can attach to chosen variables an assertion that a Boolean holds whenever one of them is referenced. [@jblow-2018-02-05-super-stream-sunday-more-compiler-debugging, 0:16:56] [@jblow-2017-07-10-q-constructors-destructors, 0:36:51] [@jblow-stream-2019-09-04-game-development-do-list-infinity-war, 0:45:54]

A metaprogram can run error checks that go beyond those the compiler normally performs, and such checks can be more intricate than the compiler's own. Such a check can flag a condition and attach an error that points to an explanation of why the condition is undesirable. Checks made by a metaprogram run again when the code is recompiled. [@jblow-stream-2019-01-29-programming-slideshow-software-from-scratch-0qdfsluqkv0, 0:17:39] [@jblow-2020-03-30-discussion-making-programming-language-parsers, 2:35:30] [@jblow-2017-01-25-livestream-compiler-refactoring-cleanup, 1:19:15] [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 1:21:25]

### Libraries and builds

A metaprogram can produce a library and link it into the program. Libraries can be altered from a metaprogram: a method can be swapped for another, members can be added, and defects can be corrected. Given a procedure, a metaprogram can find the structs that take it as their constructor. [@jblow-stream-2019-01-29-libraries-discussion, 0:56:22] [@jblow-stream-2019-01-29-libraries-discussion, 1:58:04] [@jblow-stream-2019-01-29-compiler-debugging-maybe-optimization-1, 2:09:25]

A metaprogram can construct another metaprogram. A metaprogram can route source files through a preprocessor the programmer chooses. [@jblow-stream-2019-01-29-compiler-demo-small-features-improvements, 1:24:01] [@jblow-2024-09-16-compiler-q-september-2024, 1:09:53] [@jblow-2017-02-07-compiler-debugging-x64-stuff-implicit-cast, 2:41:48] [@jblow-stream-2020-06-22-game-pro-gramming-fixing-movement-problems, 2:56:58]

### Workspaces and output

A metaprogram can drive the compilation of a given program, and it can launch workspaces that compile other programs or pieces of them. A main program compiled from a metaprogram takes place in a separate workspace whose settings may differ. A metaprogram can set `Build_Options.do_output` to `false`, which stops the workspace from emitting an executable. The programmer can control where executables are placed through a metaprogram. [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 1:16:53] [@jblow-stream-2020-12-03-programming-3, 1:26:37] [@jblow-stream-2019-09-04-full-stack-parser-combinators-websockets, 5:33:27] [@valigo-2026-06-16-power-simplicity-jai, 0:09:10] [@jblow-stream-2019-01-29-programming-slideshow-software-from-scratch-0qdfsluqkv0, 0:23:12]

## Debugging metaprograms

At present, a metaprogram can be debugged effectively only with `printf` output. Debugging a metaprogram is more difficult than debugging ordinary code. A breakpoint can be set inside generated code, so that code can be inspected. Pushing metaprogramming too far can crash the compiler. [@jblow-stream-2020-01-07-metaprogramming-stuff-2, 3:36:12] [@jblow-stream-2019-01-29-compiler-demo-small-features-improvements, 1:49:33] [@wookash-podcast-2026-04-22-valigos-cursed-jai-macros, 0:23:47] [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:50:51]
