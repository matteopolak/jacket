# The metaprogram

Metaprograms, plugins, the `Compiler` module interface and test runners.

## Definition

A metaprogram is a Jai program that specifies how the rest of a program is built. It runs while Jai builds the program and exists only during compilation, so it never runs when the built program executes. Metaprograms and regular programs use the same language, and every operation available inside a metaprogram can also be performed in an ordinary program.[1][2][3][4][5]

## Forms and invocation

A metaprogram runs during compilation and controls the compiler. Code can be evaluated at nearly any location in a program during compilation. Metaprogramming in Jai takes two forms: a separate stage for metaprograms and an inline form.[6][7][8][9]

Handing the compiler a plain source file in the terminal runs no metaprogram by default. jaic has no default metaprogram to replace: a build file is compiled like any other source file, and `+Name` adds a plugin to the build.[10][11]

## Compiler directive

The `#compiler` directive can be placed on a procedure declaration. The example below shows a procedure named `write_string` whose declaration carries `#no_context` and `#compiler`.[12]

```jai
write_string :: (s: string) #no_context #compiler;
```

## Execution

Metaprograms run in a bytecode engine rather than as native machine code. The compiler currently interprets that bytecode, which makes metaprogram execution substantially slower, and metaprograms run more slowly than the compiler itself.[13][14][15]

A metaprogram runs on a separate thread while the compiler continues compiling the rest of the program. A metaprogram that occupies an entire CPU core can become a compilation bottleneck, and so can one that takes longer to run than the compile-time slack available. The compiler does not cache metaprogramming results. The compile-time system runs only one `#run` at a time.[16][17][18][19][20]

## Compiler messages

Declarations pass from the compiler to the user's program through the messaging pipeline. Each declaration remains at its stage until the user's program is finished with it, and the messaging system runs in parallel.[21][22]

The last message a metaprogram receives is a complete message, which carries the newest compiler status officially exposed to it. A metaprogram can observe compiler events, such as a file being loaded or a procedure declaration being type checked. Items reach a metaprogram in dependency order as the compiler resolves their dependencies. Source comments are not passed to metaprograms.[23][24][25][26]

## Code representation

The code a metaprogram receives is a syntax tree annotated with type information. Values handed to metaprograms carry strong types, unlike Lisp-style macro data. Each item of code arrives as a struct whose members include the kind of declaration, the expression it is bound to, and its syntactic modifiers. The compiler's intermediate representation is not available to a metaprogram at present.[27][28][29][30]

### Typechecked data

A proposal for the `Typechecked` structure keeps type-checked declarations, procedures and structs in distinct arrays, plus an array of expressions for cross-expression lookup. A proposed `Typechecked.majors` array would hold type-checked major expressions, and the kind of each one must be determined by examining its code node. The example below lists the arrays of the proposed structure.[31][32]

```jai
declarations: [] Typechecked(Code_Declaration);
procedures: [] Typechecked(Code_Procedure);
structs: [] Typechecked(Code_Struct);
expressions: [] *Code_Node;
```

## Code manipulation

A metaprogram can inspect and modify code before it is compiled, including code that already exists. Manipulation of the abstract syntax tree at compile time is described as type-safe and as carrying compile guarantees. Code must type-check before a metaprogram can change it into a different form. Metaprograms usually observe functions from the outside, after the compiler compiles them, and then operate on them.[33][34][35][36][37]

## Generated code and output

A metaprogram can declare variables and fill placeholders with values produced during compilation. Generated data can be merged into the program as a supplementary file, and a metaprogram can read details about the code it produces. A metaprogram can place extra code in the output binary and inject code while the executable is being built. A metaprogram can emit a struct that a procedure refers to before the struct has been defined.[38][39][40][41]

## Composition and workspaces

One metaprogram may construct a second one. A metaprogram can start new workspaces, each compiling another program or a fragment of one. When a metaprogram compiles the main program, that compilation runs in its own workspace and can use different settings. A metaprogram lets the programmer choose where executables are placed. Setting the workspace's `output_type` to `.NO_OUTPUT` prevents the compiler from producing an executable for that workspace, and a running build can turn output off with `do_output = false` in the options it passes to `set_build_options_dc`.[42][43][44][45][46]

## Libraries and build output

A metaprogram can build components into a library and link that library afterwards. jaic has no constructors, so no struct relies on a procedure as one.[47][48][49][50]

## Scripting

Jai code can serve as a scripting language for the compiler, and such scripts can also be built into native executables. A metaprogram can pass source files through a preprocessor that it selects.[51][52][53][54]

## Errors and debugging

### Error checking

A metaprogram can check that a procedure refers to nothing outside itself, and it can detect implicit dereferences. A metaprogram can perform error checking beyond what the compiler ordinarily provides. It can detect a condition in a codebase and emit an error that links to an explanation of why that condition is undesirable. It can also check code again whenever it is recompiled.[55][56][57][58][59][60]

### Enforcement

A metaprogram can make selected kinds of declarations non-mutable, which enforces a house style. It can also assert a Boolean's truth whenever a variable from a hand-picked set is referenced.[61][62]

### Debugging

Debugging a metaprogram is harder than debugging ordinary code. Metaprograms currently cannot be debugged effectively except with printf debugging. Generated code can be inspected, and a breakpoint can be set inside it. Taking metaprogramming too far can make the compiler crash.[63][64][65][66]

[1]: @nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language 0:30:01
[2]: @writing-my-first-2026-11-18-learning-jai-programming-episode-1 1:20:21
[3]: @jblow-stream-2021-12-10-documenting-continued 0:36:19
[4]: @jblow-stream-2021-11-22-if-jackass 0:46:53
[5]: @jblow-stream-2021-11-22-if-jackass 0:46:38
[6]: @jblow-clips-2026-10-11-jais-goal-1-million-lines-per 0:13:49
[7]: @reddit-2026-03-28-best-language-learn-prior-jai-ocvqsf3
[8]: @writing-my-first-2026-11-18-learning-jai-programming-episode-1 0:19:06
[9]: @valigo-2025-01-01-creating-performance-enhancing-tooling-gamers 0:30:19
[10]: @jblow-2020-12-06-q-programming-language-users 0:19:03
[11]: @jblow-stream-2021-04-16-default-metaparty 2:47:22
[12]: @jblow-stream-2022-07-07-bananas-resurrections 2:58:15
[13]: @jblow-clips-2026-10-11-jais-goal-1-million-lines-per 0:18:16
[14]: @jblow-stream-2020-01-07-metaprogramming-stuff-2 3:37:25
[15]: @valigo-2025-10-22-automatic-error-handling-crazy-jai 1:21:45
[16]: @jblow-stream-2020-07-23-programming-night-time-compiler-programming 0:18:55
[17]: @jblow-stream-2020-07-23-programming-night-time-compiler-programming 0:19:04
[18]: @jblow-stream-2020-06-22-programming-discussion-making-programming 4:10:31
[19]: @jblow-stream-2021-03-21-compiler-attacc-bacc-end-3 0:19:15
[20]: @jblow-stream-2019-01-29-compiler-work 2:51:46
[21]: @jblow-2017-07-27-compiler-debugging-message-phase-loop 0:50:34
[22]: @jblow-stream-2021-09-16-value 0:55:05
[23]: @jblow-2023-01-29-programming-language-q-january-2023 0:32:20
[24]: @gamelab-conference-2018-07-13-gamelab2018-jon-blows-design-decisions-creating 0:35:54
[25]: @jblow-stream-2019-09-04-compiler-restructuration 0:29:45
[26]: @jblow-stream-2021-07-21-discussion-about-notes 2:40:29
[27]: @jblow-stream-2023-01-30-new-gameplay-code-stuff-megaspoilers 1:18:16
[28]: @wookash-podcast-2026-01-24-jonathan-blow-sips-golden-monkey-talks 2:16:32
[29]: @jblow-clips-2026-09-08-jonathan-blow-who-controls-open-source 0:15:10
[30]: @jblow-stream-2021-03-22-making-gains 0:19:32
[31]: @jblow-stream-2021-09-16-value 0:19:23
[32]: @jblow-stream-2021-09-16-value 0:13:18
[33]: @reddit-2026-11-11-sell-me-jai-19shdn16etepx
[34]: @valigo-2024-12-28-epic-metaprogramming-maybe-wrapping-it-up 2:12:07
[35]: @valigo-2024-12-28-epic-metaprogramming-maybe-wrapping-it-up 2:12:23
[36]: @jblow-stream-2021-03-21-morning-compiler-programming 1:14:02
[37]: @jblow-stream-2024-11-06-compiler-q-september-2024 2:28:23
[38]: @jblow-clips-2026-09-17-jonathan-blow-running-code-compile-time 0:16:20
[39]: @jblow-2017-01-31-game-engine-programming-console-commands-cool 1:42:15
[40]: @valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as 2:23:30
[41]: @wookash-podcast-2025-02-08-raphael-luba-jai-compiler-internals 0:00:19
[42]: @jblow-stream-2019-01-29-compiler-demo-small-features-improvements 1:24:01
[43]: @jblow-stream-2020-12-03-programming-3 1:26:37
[44]: @jblow-stream-2019-09-04-full-stack-parser-combinators-websockets 5:33:27
[45]: @jblow-stream-2019-01-29-programming-slideshow-software-from-scratch-0qdfsluqkv0 0:23:12
[46]: @valigo-2026-06-16-power-simplicity-jai 0:09:10
[47]: @jblow-stream-2019-01-29-libraries-discussion 0:56:22
[48]: @jblow-stream-2019-01-29-libraries-discussion 1:58:04
[49]: @jblow-2019-10-31-livestream-metaprogramming-use-case-command-line 1:37:03
[50]: @jblow-stream-2019-01-29-compiler-debugging-maybe-optimization-1 2:09:25
[51]: @tsoding-daily-2026-06-13-ctags-vs-etags 0:25:13
[52]: @jblow-stream-2020-06-22-game-pro-gramming-fixing-movement-problems 2:56:58
[53]: @jblow-2017-02-07-compiler-debugging-x64-stuff-implicit-cast 2:41:48
[54]: @jblow-2024-09-16-compiler-q-september-2024 1:09:53
[55]: @jblow-2017-07-10-q-constructors-destructors 0:36:51
[56]: @valigo-2025-02-12-jai-enterprizzze-xml-opengl-edition-part 2:49:18
[57]: @jblow-stream-2019-01-29-compiler-profilin 1:54:56
[58]: @jblow-stream-2019-01-29-programming-slideshow-software-from-scratch-0qdfsluqkv0 0:17:39
[59]: @jblow-2020-03-30-discussion-making-programming-language-parsers 2:35:30
[60]: @valigo-2025-10-22-automatic-error-handling-crazy-jai 1:21:25
[61]: @jblow-2018-02-05-super-stream-sunday-more-compiler-debugging 0:16:56
[62]: @jblow-stream-2019-09-04-game-development-do-list-infinity-war 0:45:54
[63]: @jblow-2018-06-06-q-after-compiler-demo-small-features 0:36:51
[64]: @jblow-stream-2020-01-07-metaprogramming-stuff-2 3:36:12
[65]: @wookash-podcast-2026-04-22-valigos-cursed-jai-macros 0:23:47
[66]: @valigo-2025-11-19-integrating-more-opengl-live-jai-programming 0:50:51
