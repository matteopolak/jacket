# The metaprogram

Metaprograms, plugins, the `Compiler` module interface and test runners.

## Definition

A metaprogram is Jai code that determines how the remainder of a program is built. [@nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language, 0:30:01] A metaprogram runs only during compilation, while the program is being built, and is absent from the execution of the built program. [@jblow-stream-2021-12-10-documenting-continued, 0:36:19] [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:20:21] The metaprogram that compiles a program is itself Jai code, and metaprograms and ordinary programs are written in the same language at every level of metaprogramming. [@jblow-stream-2019-01-29-compiler-refactoring, 1:46:21] [@jblow-stream-2021-11-22-if-jackass-jtf41bsqmue, 0:46:53] [@tsoding-daily-2024-04-20-esoteric-language-development-tula-ep-02, 1:05:38] Metaprogramming can be written either as a separate stage or in inline form. [@valigo-2025-01-01-creating-performance-enhancing-tooling-gamers, 0:30:19] Anything a metaprogram can do, an ordinary program can also do. [@jblow-stream-2021-11-22-if-jackass-jtf41bsqmue, 0:46:38]

## Compile-time execution

### Execution

The compiler starts a metaprogram at compile time, and the metaprogram runs inside the compiler and controls compilation. [@jblow-clips-2026-10-11-jais-goal-1-million-lines-per, 0:13:49] [@jblow-stream-2019-01-29-compiler-demo-small-features-improvements, 0:17:55] A metaprogram can modify the program being compiled. [@jblow-stream-2019-01-29-compiler-demo-small-features-improvements, 0:17:55] Metaprograms execute in a bytecode engine, not as native code. [@jblow-clips-2026-10-11-jais-goal-1-million-lines-per, 0:18:16] At present the compiler interprets metaprogram bytecode, which is substantially slower. [@jblow-stream-2020-01-07-metaprogramming-stuff-2, 3:37:25] A metaprogram runs more slowly than the compiler does. [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 1:21:45] The module compiler turns a module's definitions into bytecode. [@tsoding-daily-2021-06-01-why-do-i-need-global-variables, 0:18:16]

A metaprogram occupies its own thread, and compilation of the other code continues meanwhile. [@jblow-stream-2020-07-23-programming-night-time-compiler-programming, 0:18:55] A metaprogram that keeps one CPU core fully busy can form a bottleneck for compilation. [@jblow-stream-2020-07-23-programming-night-time-compiler-programming, 0:19:04] Results of metaprograms are not cached by the compiler backend. [@jblow-stream-2021-03-21-compiler-attacc-bacc-end-3, 0:19:15]

### Running code at compile time

Only one `#run` executes at any moment. [@jblow-stream-2019-01-29-compiler-work, 2:51:46] Jai can run code at compile time from nearly any position in a program. [@reddit-2026-03-28-best-language-learn-prior-jai-ocvqsf3]

## Information available to metaprograms

A metaprogram sees code as a syntax tree that is typed and carries type information. [@jblow-stream-2023-01-30-new-gameplay-code-stuff-megaspoilers, 1:18:16] Metaprograms receive strongly typed values rather than Lisp-style macro data. [@wookash-podcast-2026-01-24-jonathan-blow-sips-golden-monkey-talks, 2:16:32] Information about declarations is passed to metaprograms in defined structs whose members include the declaration type, the expression it binds, and its syntactic modifiers. [@jblow-clips-2026-09-08-jonathan-blow-who-controls-open-source, 0:15:10]

The abstract syntax tree can be altered during compilation. [@valigo-2024-12-28-epic-metaprogramming-maybe-wrapping-it-up, 2:12:07] Code can be read and rewritten by compile-time metaprogramming before it is compiled. [@reddit-2026-11-11-sell-me-jai-19shdn16etepx] Compile-time manipulation of code is type-safe and carries compile-time guarantees. [@valigo-2024-12-28-epic-metaprogramming-maybe-wrapping-it-up, 2:12:23]

A metaprogram can inspect the code of a program, and can examine a procedure and confirm that it contains no references to external things. [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 0:54:57] [@jblow-2017-07-10-q-constructors-destructors, 0:36:51] A metaprogram can find the structs for which a given procedure serves as a constructor. [@jblow-stream-2019-01-29-compiler-debugging-maybe-optimization-1, 2:09:25]

### Compiler events and messages

A metaprogram can receive compiler events, such as a file being loaded or a procedure declaration being type checked. [@gamelab-conference-2018-07-13-gamelab2018-jon-blows-design-decisions-creating, 0:35:54] A metaprogram observes items in dependency order as they pass through. [@jblow-stream-2019-09-04-compiler-restructuration, 0:29:45] The last message a metaprogram receives is complete, and it carries the most recent compiler status that is officially exposed. [@jblow-2023-01-29-programming-language-q-january-2023, 0:32:20] The compiler's intermediate representation is not passed to metaprograms at present. [@jblow-stream-2021-03-22-making-gains, 0:19:32] Comments in source code are not given to metaprograms at present. [@jblow-stream-2021-07-21-discussion-about-notes, 2:40:29] Metaprograms usually view functions from outside, because the compiler can compile a function and then operate on the result. [@jblow-stream-2024-11-06-compiler-q-september-2024, 2:28:23]

Declarations are handed to the user's program, and the pipeline does not advance a declaration until that program has finished with it. [@jblow-2017-07-27-compiler-debugging-message-phase-loop, 0:50:34] Yielding within the compiler makes the enclosing procedure return `false`, and no long jump is involved. [@jblow-stream-2019-01-29-compiler-programming-6, 1:08:56]

## Generated code

A metaprogram can create variable declarations and fill placeholders with data computed at compile time. [@jblow-clips-2026-09-17-jonathan-blow-running-code-compile-time, 0:16:20] Output of a metaprogram is produced during compilation and merged into the build as a separate file. [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 1:42:15] Code can be injected into a program while the executable is built. [@reddit-2025-05-16-why-dont-jai-users-share-their-msn1uew] Code run during compilation can alter types and target code, and the result is inserted into the executable. [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 2:23:30] A metaprogram can create a struct that a procedure refers to before the struct is declared. [@wookash-podcast-2025-02-08-raphael-luba-jai-compiler-internals, 0:00:19] A metaprogram can list the files in a folder and add generated code to the build while compilation runs. [@david-styrbjorn-2025-08-15-small-metaprogramming-experiment, 0:05:38]

A metaprogram can output a complete program listing. [@jblow-stream-2019-01-29-compiler-profilin, 1:54:56] A metaprogram can print a struct through a generated printing procedure. [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 5:04:38] A metaprogram can generate a structure-of-arrays (SOA) version of an array-of-structs (AOS) data structure. [@jblow-2019-11-02-implementing-user-level-soa-functionality-part, 0:00:34]

Generated code can be examined and debugged, and a breakpoint can be placed inside it. [@wookash-podcast-2026-04-22-valigos-cursed-jai-macros, 0:23:47] Metaprograms can read information about the items they generate. [@tsoding-daily-2024-04-20-esoteric-language-development-tula-ep-02, 1:05:43]

A metaprogram can change existing code and modify a whole program. [@jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer, 3:52:51] [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 1:37:03]

GLSL source can be compiled by a metaprogram at compile time. [@jblow-stream-2020-06-22-game-pro-gramming-fixing-movement-problems, 2:56:58] Source files can be passed through a preprocessor of the programmer's choice during compilation. [@jblow-2017-02-07-compiler-debugging-x64-stuff-implicit-cast, 2:41:48] One metaprogram can generate another metaprogram. [@jblow-stream-2019-01-29-compiler-demo-small-features-improvements, 1:24:01]

## Build control

A metaprogram can build a library and link that library into the program. [@jblow-stream-2019-01-29-libraries-discussion, 0:56:22] A metaprogram chooses where produced executables are placed. [@jblow-stream-2019-01-29-programming-slideshow-software-from-scratch, 0:23:12] Compile-time metaprogramming can target Muscle rather than glibc when producing binaries. [@jblow-2024-09-16-compiler-q-september-2024, 1:09:53]

Setting `Build_Options.do_output` to `false` in a custom metaprogram stops the compiler producing an executable for that workspace. [@valigo-2026-06-16-power-simplicity-jai, 0:09:10] Passing a command-line option substitutes another metaprogram for the default one. [@jblow-stream-2021-04-16-default-metaparty, 2:47:22] By default, invoking the compiler on a single source file starts no metaprogram. [@jblow-2020-12-06-q-programming-language-users, 0:19:03]

A metaprogram can start workspaces that compile other programs or parts of programs. [@jblow-stream-2020-12-03-programming-3, 1:26:37] The workspace that compiles a main program differs from the metaprogram's own workspace, and the two may use different settings. [@jblow-stream-2019-09-04-full-stack-parser-combinators-websockets, 5:33:27] Scripts for the compiler can be written in Jai and built as native executables. [@tsoding-daily-2026-06-13-ctags-vs-etags, 0:25:13]

## Checks and diagnostics

A metaprogram can perform error checks beyond those the compiler usually does. [@jblow-stream-2019-01-29-programming-slideshow-software-from-scratch, 0:17:39] A metaprogram can recognise a flagged pattern and raise an error that contains a link explaining why the pattern is undesirable. [@jblow-2020-03-30-discussion-making-programming-language-parsers, 2:35:30] A metaprogram can enforce a house style under which selected kinds of declarations are non-mutable. [@jblow-2018-02-05-super-stream-sunday-more-compiler-debugging, 0:16:56] A metaprogram can require a Boolean to hold whenever any of a chosen set of variables is referenced. [@jblow-stream-2019-09-04-game-development-do-list-infinity-war-8m18cu5ya9g, 0:45:54] A metaprogram can check code each time it is recompiled. [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 1:21:25]

Code must type-check correctly before a metaprogram can change it. [@jblow-stream-2021-03-21-morning-compiler-programming, 1:14:02] A metaprogram can miss a command even though its generated output says it registers that command. [@jblow-stream-2019-01-29-gameplay-code-help-fill-out-games, 1:29:39] Some things that can be done with a metaprogram may instead be built into Jai, which gives clearer errors and stronger type-information support. [@jblow-2018-09-20-game-engine-programming-animation-graph-features, 3:10:40]

`or else` and `or return` can be implemented as metaprograms. [@valigo-2025-02-12-jai-enterprizzze-xml-opengl-edition-part, 2:49:10] A metaprogram can detect implicit dereferences. [@valigo-2025-02-12-jai-enterprizzze-xml-opengl-edition-part, 2:49:18]

## Limits and debugging

Printf-style output is the only effective way to debug metaprograms at present. [@jblow-stream-2020-01-07-metaprogramming-stuff-2, 3:36:12] Debugging a metaprogram is harder than debugging ordinary code. [@jblow-stream-2019-01-29-compiler-demo-small-features-improvements, 1:49:33] Excessive use of metaprogramming can make the compiler crash. [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:50:51]
