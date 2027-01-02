# The metaprogram

A metaprogram is a Jai program that specifies how the rest of a program is built.

[Compiler messages](messages.md) and [workspaces](workspaces.md) have their own pages.

## Definition

A metaprogram runs while Jai builds the program and exists only during compilation, so it never runs when the built program executes. Metaprograms and regular programs use the same language, and every operation available inside a metaprogram can also be performed in an ordinary program.[1][2][3][4][5]

## Forms and invocation

Code can be evaluated at nearly any location in a program during compilation. Metaprogramming in Jai takes two forms: a separate metaprogram that controls the compiler, and [`#run`](directives-run.md) code inside the program.[6][7][8][9]

## `#compiler`

The `#compiler` directive can stand in place of a procedure's body, after other directives, as in a declaration ending `#no_context #compiler;`.[10]

## Execution

A metaprogram runs in the compiler's bytecode interpreter rather than as native machine code.[11][12] It runs on its own thread while the compiler goes on compiling the rest of the program.[13][14]

## Compiler messages

Declarations reach the metaprogram as [messages](messages.md), and a metaprogram can observe compiler events, such as a file being loaded or a procedure declaration being type checked.[15] Source comments are not passed to metaprograms.[16]

## Code representation

The code a metaprogram receives is a syntax tree annotated with type information.[17] Values handed to metaprograms carry strong types, unlike Lisp-style macro data. Each item of code arrives as a struct whose members include the kind of declaration, the expression it is bound to and its syntactic modifiers.[18][19] The compiler's intermediate representation is not available to a metaprogram.[20]

## Code manipulation

A metaprogram can inspect and modify code before it is compiled, including code that already exists.[21] Manipulation of the syntax tree at compile time is type-safe.[22][23] Code must type check before a metaprogram can change it into a different form.[24] What a procedure body contains is known only once the body is compiled, so that information cannot be fed back into the same procedure's compilation.[25]

## The Compiler module

The compiler can be used as a library while code runs at compile time, but it is not available to code that runs at runtime. A call to `compiler_report` made at runtime stops the program with an error, because the compiler's routines may be called only from inside the compiler.[26][27]

### Code retrieval

`compiler_get_code()` may be given an optional second argument, which supplies the scope that is copied into the returned `Code`.[28]

### Reporting

`compiler_report(message, loc, mode)` reports a problem at `loc`, which is the call site by default.[29] `mode` selects an error, a warning or information, and is an error by default.[30] `.ERROR_CONTINUABLE` reports an error and lets the reporting code go on, so that it can report more than one.[31] After a `.WARNING` the build continues.[32] A second form takes a file name, line number and character number in place of a location.[33]

## Generated code and output

A metaprogram can declare variables and fill placeholders with values produced during compilation.[34] Generated data can be merged into the program as a supplementary file.[35] A metaprogram can emit a struct that a procedure refers to before the struct has been defined.[36]

## Composition and workspaces

One metaprogram may construct a second one.[37] A metaprogram can start new [workspaces](workspaces.md), each compiling another program or a fragment of one.[38] When a metaprogram compiles the main program, that compilation runs in its own workspace and can use different settings.[39] A metaprogram lets the programmer choose where executables are placed.[40] Setting a workspace's `output_type` to `.NO_OUTPUT` keeps it from producing an executable, and a running build can turn output off with `do_output = false` in the options it passes to `set_build_options_dc`.[41][42]

## Libraries and build output

A metaprogram can build components into a library and link that library afterwards.[43]

## Scripting

Jai code can serve as a scripting language for the compiler, and such scripts can also be built into native executables.[44] A metaprogram can pass source files through a preprocessor that it selects.[45]

## Errors and debugging

### Error checking

A metaprogram can check that a procedure refers to nothing outside itself, and it can detect implicit dereferences.[46][47] A metaprogram can perform error checking beyond what the compiler ordinarily provides.[48] It can detect a condition in a codebase and emit an error that links to an explanation of why that condition is undesirable.[49] It can also check code again whenever it is recompiled.[50]

### Enforcement

A metaprogram can make selected kinds of declarations non-mutable, which enforces a house style.[51]

### Debugging

Generated code can be inspected, and a breakpoint can be set inside it.[52]

## Metaprogram plugins

Compiler plugins can execute arbitrary computation at compile time.[53]

### Setup

A metaprogram that imports `Metaprogram_Plugins` calls `init_plugins()`, even with an empty list of plugins. The call fills in the placeholder that holds the code importing and creating the requested plugins, so a metaprogram that imports the module without calling it does not compile.[54]

### Usage

A plugin may store long-term state in a custom struct, and on entry to its procedures the `*Metaprogram_Plugin` pointer is cast to that struct to access the state. A program can invoke several metaprogram plugins programmatically from its custom metaprogram.[55][56]

## Test framework

A test framework can be written as a metaprogram plugin and added to an ordinary program. Such a plugin can give the test runner a workspace of its own, and it discovers tests by metaprogramming: it reads the declarations of each workspace and selects procedures whose names begin with `test`.[57][58][59]

## Test runner

A runner written this way can produce one executable that starts the separately compiled test executables.[60]

## Extensions

[Metaprogram extensions](../extensions/metaprogram-extensions.md): starting a build, plugins, tests and debugging compile-time code.

[1]: @nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language 0:30:01
[2]: @writing-my-first-2026-11-18-learning-jai-programming-episode-1 1:20:21
[3]: @jblow-stream-2021-12-10-documenting-continued 0:36:19
[4]: @jblow-stream-2021-11-22-if-jackass 0:46:53
[5]: @jblow-stream-2021-11-22-if-jackass 0:46:38
[6]: @jblow-clips-2026-10-11-jais-goal-1-million-lines-per 0:13:49
[7]: @reddit-2026-03-28-best-language-learn-prior-jai-ocvqsf3
[8]: @writing-my-first-2026-11-18-learning-jai-programming-episode-1 0:19:06
[9]: @valigo-2025-01-01-creating-performance-enhancing-tooling-gamers 0:30:19
[10]: @jblow-stream-2022-07-07-bananas-resurrections 2:58:15
[11]: @jblow-clips-2026-10-11-jais-goal-1-million-lines-per 0:18:16
[12]: @jblow-stream-2020-01-07-metaprogramming-stuff-2 3:37:25
[13]: @jblow-stream-2020-07-23-programming-night-time-compiler-programming 0:18:55
[14]: @jblow-stream-2020-06-22-programming-discussion-making-programming 4:10:31
[15]: @gamelab-conference-2018-07-13-gamelab2018-jon-blows-design-decisions-creating 0:35:54
[16]: @jblow-stream-2021-07-21-discussion-about-notes 2:40:29
[17]: @jblow-stream-2023-01-30-new-gameplay-code-stuff-megaspoilers 1:18:16
[18]: @wookash-podcast-2026-01-24-jonathan-blow-sips-golden-monkey-talks 2:16:32
[19]: @jblow-clips-2026-09-08-jonathan-blow-who-controls-open-source 0:15:10
[20]: @jblow-stream-2021-03-22-making-gains 0:19:32
[21]: @reddit-2026-11-11-sell-me-jai-19shdn16etepx
[22]: @valigo-2024-12-28-epic-metaprogramming-maybe-wrapping-it-up 2:12:07
[23]: @valigo-2024-12-28-epic-metaprogramming-maybe-wrapping-it-up 2:12:23
[24]: @jblow-stream-2021-03-21-morning-compiler-programming 1:14:02
[25]: @jblow-stream-2024-11-06-compiler-q-september-2024 2:28:23
[26]: @valigo-2025-02-27-opengl-loader-library-jai-from-scratch 2:30:48
[27]: @jblow-stream-2021-03-22-metaprogram-stuff 1:28:45
[28]: @jblow-stream-2021-07-11-someday-we-will-have-created-enough 1:17:14
[29]: @valigo-2026-05-19-world-not-ready-jai 0:22:24
[30]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec 0:02:03
[31]: @ostef/Fenetres module.jai:372
[32]: @cbouwense/terraria-clone build.jai:123
[33]: @brokenprogrammer/quake-mdl-viewer build.jai:135
[34]: @jblow-clips-2026-09-17-jonathan-blow-running-code-compile-time 0:16:20
[35]: @jblow-2017-01-31-game-engine-programming-console-commands-cool 1:42:15
[36]: @wookash-podcast-2025-02-08-raphael-luba-jai-compiler-internals 0:00:19
[37]: @jblow-stream-2019-01-29-compiler-demo-small-features-improvements 1:24:01
[38]: @jblow-stream-2020-12-03-programming-3 1:26:37
[39]: @jblow-stream-2019-09-04-full-stack-parser-combinators-websockets 5:33:27
[40]: @jblow-stream-2019-01-29-programming-slideshow-software-from-scratch-0qdfsluqkv0 0:23:12
[41]: @onelivesleft/jai-cookbook compiling/generate_code_for_tags.jai:14
[42]: @valigo-2026-06-16-power-simplicity-jai 0:09:10
[43]: @jblow-stream-2019-01-29-libraries-discussion 0:56:22
[44]: @tsoding-daily-2026-06-13-ctags-vs-etags 0:25:13
[45]: @jblow-2017-02-07-compiler-debugging-x64-stuff-implicit-cast 2:41:48
[46]: @jblow-2017-07-10-q-constructors-destructors 0:36:51
[47]: @valigo-2025-02-12-jai-enterprizzze-xml-opengl-edition-part 2:49:18
[48]: @jblow-stream-2019-01-29-programming-slideshow-software-from-scratch-0qdfsluqkv0 0:17:39
[49]: @jblow-2020-03-30-discussion-making-programming-language-parsers 2:35:30
[50]: @valigo-2025-10-22-automatic-error-handling-crazy-jai 1:21:25
[51]: @jblow-2018-02-05-super-stream-sunday-more-compiler-debugging 0:16:56
[52]: @wookash-podcast-2026-04-22-valigos-cursed-jai-macros 0:23:47
[53]: @jblow-stream-2020-12-04-more-kompilerkleanup 1:21:11
[54]: @jblow-stream-2025-07-14-compiler-game-programming 0:58:40
[55]: @jblow-stream-2025-07-14-compiler-game-programming 1:42:22
[56]: @valigo-2026-06-16-power-simplicity-jai 0:36:52
[57]: @valigo-2025-11-05-systems-programming-linux-jai-test-runner 2:09:13
[58]: @valigo-2025-10-15-test-runner-from-scratch-advanced 0:22:27
[59]: @jblow-stream-2019-01-29-compiler-debugging-simplification-programming 0:30:54
[60]: @valigo-2025-10-15-test-runner-from-scratch-advanced 3:16:44
