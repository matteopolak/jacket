# The metaprogram

What a metaprogram is, when it runs, what it receives from the compiler and what it can do to the build.

## Definition

A metaprogram is a Jai program that specifies how the rest of a program is built. It runs while Jai builds the program and exists only during compilation, so it never runs when the built program executes. Metaprograms and regular programs use the same language, and every operation available inside a metaprogram can also be performed in an ordinary program.[1][2][3][4][5]

## Forms and invocation

Code can be evaluated at nearly any location in a program during compilation. Metaprogramming in Jai takes two forms: a separate metaprogram that controls the compiler, and `#run` code inside the program.[6][7][8][9]

## `#compiler`

The `#compiler` directive can stand in place of a procedure's body, after other directives, as in a declaration ending `#no_context #compiler;`.[10]

## Execution

A metaprogram runs in the compiler's bytecode interpreter rather than as native machine code.[11][12]

A metaprogram runs on its own thread while the compiler goes on compiling the rest of the program.[13][14]

## Compiler messages

Declarations reach the metaprogram as messages, and the compiler waits for the metaprogram to handle a parsed or type checked message before it takes that code further; [compiler messages](messages.md) gives the order.[15][16]

The last message of a workspace is `COMPLETE`, whose `error_code` says whether the build succeeded.[17][18][19] A metaprogram can observe compiler events, such as a file being loaded or a procedure declaration being type checked.[20] Items reach a metaprogram in dependency order as the compiler resolves their dependencies.[21] Source comments are not passed to metaprograms.[22]

## Code representation

The code a metaprogram receives is a syntax tree annotated with type information.[23] Values handed to metaprograms carry strong types, unlike Lisp-style macro data. Each item of code arrives as a struct whose members include the kind of declaration, the expression it is bound to, and its syntactic modifiers.[24][25] The compiler's intermediate representation is not available to a metaprogram.[26]

## Code manipulation

A metaprogram can inspect and modify code before it is compiled, including code that already exists.[27] Manipulation of the syntax tree at compile time is type-safe.[28][29] Code must type check before a metaprogram can change it into a different form.[30] What a procedure body contains is known only once the body is compiled, so that information cannot be fed back into the same procedure's compilation.[31]

## Generated code and output

A metaprogram can declare variables and fill placeholders with values produced during compilation.[32] Generated data can be merged into the program as a supplementary file.[33] A metaprogram can emit a struct that a procedure refers to before the struct has been defined.[34]

## Composition and workspaces

One metaprogram may construct a second one.[35] A metaprogram can start new workspaces, each compiling another program or a fragment of one.[36] When a metaprogram compiles the main program, that compilation runs in its own workspace and can use different settings.[37] A metaprogram lets the programmer choose where executables are placed.[38] Setting a workspace's `output_type` to `.NO_OUTPUT` keeps it from producing an executable, and a running build can turn output off with `do_output = false` in the options it passes to `set_build_options_dc`.[39][40]

## Libraries and build output

A metaprogram can build components into a library and link that library afterwards.[41]

## Scripting

Jai code can serve as a scripting language for the compiler, and such scripts can also be built into native executables.[42] A metaprogram can pass source files through a preprocessor that it selects.[43]

## Errors and debugging

### Error checking

A metaprogram can check that a procedure refers to nothing outside itself, and it can detect implicit dereferences.[44][45] A metaprogram can perform error checking beyond what the compiler ordinarily provides.[46] It can detect a condition in a codebase and emit an error that links to an explanation of why that condition is undesirable.[47] It can also check code again whenever it is recompiled.[48]

### Enforcement

A metaprogram can make selected kinds of declarations non-mutable, which enforces a house style.[49]

### Debugging

Generated code can be inspected, and a breakpoint can be set inside it.[50]

## Extensions

[Metaprogram extensions](../extensions/metaprogram-extensions.md): starting a build, plugins and debugging compile-time code.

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
[15]: @jblow-2017-07-27-compiler-debugging-message-phase-loop 0:50:34
[16]: @jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery 0:09:25
[17]: @jblow-stream-2023-06-29-try-editor 0:36:13
[18]: @jblow-stream-2022-07-31-value-go-brrrrrrr 0:13:44
[19]: @jblow-2023-01-29-programming-language-q-january-2023 0:32:20
[20]: @gamelab-conference-2018-07-13-gamelab2018-jon-blows-design-decisions-creating 0:35:54
[21]: @jblow-stream-2019-09-04-compiler-restructuration 0:29:45
[22]: @jblow-stream-2021-07-21-discussion-about-notes 2:40:29
[23]: @jblow-stream-2023-01-30-new-gameplay-code-stuff-megaspoilers 1:18:16
[24]: @wookash-podcast-2026-01-24-jonathan-blow-sips-golden-monkey-talks 2:16:32
[25]: @jblow-clips-2026-09-08-jonathan-blow-who-controls-open-source 0:15:10
[26]: @jblow-stream-2021-03-22-making-gains 0:19:32
[27]: @reddit-2026-11-11-sell-me-jai-19shdn16etepx
[28]: @valigo-2024-12-28-epic-metaprogramming-maybe-wrapping-it-up 2:12:07
[29]: @valigo-2024-12-28-epic-metaprogramming-maybe-wrapping-it-up 2:12:23
[30]: @jblow-stream-2021-03-21-morning-compiler-programming 1:14:02
[31]: @jblow-stream-2024-11-06-compiler-q-september-2024 2:28:23
[32]: @jblow-clips-2026-09-17-jonathan-blow-running-code-compile-time 0:16:20
[33]: @jblow-2017-01-31-game-engine-programming-console-commands-cool 1:42:15
[34]: @wookash-podcast-2025-02-08-raphael-luba-jai-compiler-internals 0:00:19
[35]: @jblow-stream-2019-01-29-compiler-demo-small-features-improvements 1:24:01
[36]: @jblow-stream-2020-12-03-programming-3 1:26:37
[37]: @jblow-stream-2019-09-04-full-stack-parser-combinators-websockets 5:33:27
[38]: @jblow-stream-2019-01-29-programming-slideshow-software-from-scratch-0qdfsluqkv0 0:23:12
[39]: @onelivesleft/jai-cookbook compiling/generate_code_for_tags.jai:14
[40]: @valigo-2026-06-16-power-simplicity-jai 0:09:10
[41]: @jblow-stream-2019-01-29-libraries-discussion 0:56:22
[42]: @tsoding-daily-2026-06-13-ctags-vs-etags 0:25:13
[43]: @jblow-2017-02-07-compiler-debugging-x64-stuff-implicit-cast 2:41:48
[44]: @jblow-2017-07-10-q-constructors-destructors 0:36:51
[45]: @valigo-2025-02-12-jai-enterprizzze-xml-opengl-edition-part 2:49:18
[46]: @jblow-stream-2019-01-29-programming-slideshow-software-from-scratch-0qdfsluqkv0 0:17:39
[47]: @jblow-2020-03-30-discussion-making-programming-language-parsers 2:35:30
[48]: @valigo-2025-10-22-automatic-error-handling-crazy-jai 1:21:25
[49]: @jblow-2018-02-05-super-stream-sunday-more-compiler-debugging 0:16:56
[50]: @wookash-podcast-2026-04-22-valigos-cursed-jai-macros 0:23:47
