# Workspaces

Creating, configuring and compiling workspaces.

## Workspace model

A workspace is an isolated environment in which the compiler performs its work, and it holds one program. The compiler can make several workspaces, and each one can stand for a separate program or a DLL. Each workspace keeps its own import set, namespace set, type set and build options. A procedure in one workspace cannot be called directly from another. Work done by the compiler takes place inside a workspace, and code can control when that work happens. [@jblow-stream-2021-04-16-default-metaparty, 0:32:40] [@jblow-stream-2019-09-04-compiler-restructuration, 0:29:29] [@valigo-2026-06-16-power-simplicity-jai, 0:03:29] [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 1:55:12] [@jblow-stream-2019-09-04-compiler-restructuration, 0:35:11]

Compiling a program happens inside a workspace, which provides no sandboxing. A value of `workspace` is an identifier and not a structure. Workspaces are sealed, which is intended to stop interference between workspaces compiled in the same compile-time process. Code in one workspace that relies on imported modules or global data leaves the target program of another workspace unaffected. Unless a program deliberately crosses between them, code in separate workspaces remains distinct. [@jblow-stream-2019-01-29-programming-slideshow-software-from-scratch-0qdfsluqkv0, 0:18:03] [@tsoding-daily-2022-06-27-custom-hot-reloading-jai, 0:18:48] [@jblow-2017-01-25-livestream-compiler-refactoring-cleanup, 2:37:17] [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 1:57:08] [@jblow-2015-10-15-demo-self-browsing-code-compiler-message, 0:03:22]

## Creating workspaces

By default, code is placed in one workspace, and the compiler has a workspace of its own even when the user never creates one. When the compiler processes a program file, it creates a workspace for that file without the user managing workspaces directly. Making a new workspace happens at compile time. A workspace may be given a target program, a set of options and initial files when it is set up. [@jblow-2015-10-15-demo-self-browsing-code-compiler-message, 1:22:31] [@unofficial-abner-coimbre-2019-01-11-1-jai-wednesday-language-basics, 1:08:28] [@unofficial-abner-coimbre-2019-01-11-2-jai-wednesday-workspaces, 0:23:24] [@unofficial-abner-coimbre-2019-01-11-2-jai-wednesday-workspaces, 0:26:23]

A workspace may be made to gather source files, and a further workspace may be set up for running tests. Source files may be placed into a workspace, and when that happens the compiler starts compiling them and reports messages about them. Strings can also be inserted while compiling, and such a workspace yields a library or an executable. [@tsoding-daily-2026-04-04-raylib-from-jai, 0:16:28] [@valigo-2025-01-17-releasing-else-return-macros-today, 0:32:28] [@tsoding-daily-2026-04-04-raylib-from-jai, 0:16:13]

A build script can place extra code or libraries into a workspace. Once the build script finishes, the compiler launches a thread that compiles the added file using that workspace's options. Besides the workspace in which the build script runs, a compilation script may make another workspace that holds the target application. One workspace may have authority to put things into another. [@unofficial-abner-coimbre-2019-01-11-0-jai-wednesday-intro, 0:45:29] [@unofficial-abner-coimbre-2019-01-11-0-jai-wednesday-intro, 0:45:53] [@tsoding-daily-2026-06-13-ctags-vs-etags, 0:17:33] [@jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen, 2:29:50]

## Build options

Build options set on a workspace apply to the files compiled within it. A program may create several workspaces, giving each a separate duplicate of the `Build_Options` struct. A program can also create a workspace with its own build options that produces a separate executable. [@unofficial-abner-coimbre-2019-01-11-0-jai-wednesday-intro, 0:45:43] [@unofficial-abner-coimbre-2019-01-11-0-jai-wednesday-intro, 0:51:53] [@jblow-2017-05-25-demo-relative-pointers, 0:40:51]

The procedure `set_build_options` accepts a workspace as its second argument and applies the options to that workspace. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:47:26]

```jai
set_build_options(options, p.workspace);
```

Passing the value of `get_current_workspace()` to `get_build_options` returns the build options of the current workspace. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:47:17]

```jai
get_build_options(get_current_workspace());
```

## Output type

Unless its output type is changed, a workspace produces an executable. A workspace may be configured so that it creates no executable, yet its code still runs during compilation. A workspace whose output is neither an executable, nor a library, nor anything else is treated as a metaprogram. A program can create several workspaces and choose separately for each whether it produces an executable. Leaving the executable name unset makes the workspace compile without emitting an executable. Assigning `.NO_OUTPUT` to `output_type` in the options compiles a workspace without producing an executable. [@jblow-stream-2021-03-22-metaprogram-stuff, 2:04:19] [@unofficial-abner-coimbre-2019-01-11-2-jai-wednesday-workspaces, 0:54:30] [@jblow-stream-2019-09-04-compiler-game-bug-divestment-program, 1:23:44] [@unofficial-abner-coimbre-2019-01-11-2-jai-wednesday-workspaces, 0:52:15] [@jblow-2016-03-04-demo-code-modification, 0:30:53] [@jblow-stream-delivering-value-people, 1:47:01]

```jai
options.output_type = .NO_OUTPUT;
```

## Compile-time workspace

While compiling, the language supplies an additional workspace whose imports are host-side modules. This workspace is separate from the target's runtime environment. Workspaces keep code that runs at compile time apart from runtime code. [@jblow-clips-2026-10-23-jonathan-blow-what-jai-needs-before, 0:06:16] [@jblow-stream-2024-11-06-compiler-q-september-2024, 0:34:11] [@jblow-stream-2023-02-18-compiler-q-people, 0:12:40]

## Subsystems

A workspace has a type table packer, a bytecode runner, a bytecode generator, a lexer and a parser among its subsystems. It also gives access to a backend. The compiler can have several instances of these subsystems, and hooks attached to those instances can handle directives and ordinary keywords. Under user control, a workspace may halt once parsing is complete, or run its bytecode runner and its backend as separate steps. A user may direct the parser to repeat a phase over code that was newly generated at compile time. [@unofficial-abner-coimbre-2019-01-11-1-jai-wednesday-language-basics, 1:08:36] [@unofficial-abner-coimbre-2019-01-11-2-jai-wednesday-workspaces, 0:34:09] [@unofficial-abner-coimbre-2019-01-11-1-jai-wednesday-language-basics, 1:08:49] [@unofficial-abner-coimbre-2019-01-11-2-jai-wednesday-workspaces, 0:34:51] [@unofficial-abner-coimbre-2019-01-11-2-jai-wednesday-workspaces, 0:35:03]

## Metaprograms

A metaprogram can make workspaces and build target programs within them. It can open a second workspace to hold a program that it intends to build, and it can open another workspace while an existing one is being compiled. A project can be compiled with several workspaces, and one program can be compiled as several variants, such as a debug and a release build, each in its own workspace. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 1:48:30] [@jblow-stream-2021-03-22-metaprogram-stuff, 2:01:05] [@unofficial-abner-coimbre-2019-01-11-2-jai-wednesday-workspaces, 0:26:08]

A metaprogram's workspace is siloed, but while dependencies are resolved it can inspect the workspace of another program. The compiler keeps the syntax trees of a workspace and other memory valid, so memory handed to a metaprogram stays usable. [@jblow-stream-2019-09-04-compiler-restructuration, 0:29:36] [@raphael-luba-2026-05-14-jai-bindings-generator-episode-69-105, 3:06:50]

## Messages and completion

The compiler's messaging is one-to-many: a single listener may hear about several workspaces. Listening between workspaces is meant to form a strict hierarchy, although passing workspace IDs can let workspaces listen to one another. Messages from sub-workspaces can reach a metaprogram by way of a pipeline. [@jblow-stream-2019-09-04-compiler-game-bug-divestment-program-qh0e7yvpss, 0:24:25] [@jblow-stream-2019-09-04-compiler-game-bug-divestment-program-qh0e7yvpss, 2:31:55] [@jblow-stream-2020-12-03-programming-3, 1:27:08]

A compile completion message marks a defined point ahead of the executable being created, at which a program-wide audit can run. Compiler messages can be used by a program to find out the moment a workspace has finished. A workspace completes once the program it contains has finished compiling. [@jblow-2015-10-15-demo-self-browsing-code-compiler-message, 1:07:44] [@unofficial-abner-coimbre-2019-01-11-2-jai-wednesday-workspaces, 0:55:06] [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 2:33:17]

When a compiler error occurs, a program may mark a workspace as failed. If it later recovers from that error or chooses to disregard it, the program may mark the workspace as okay again. [@kevin-finn-2021-08-04-implementing-hot-reloading-web-server-jai, 0:37:28]

The procedure `complete_workspace` stops at once when the workspace's output type is anything other than `EXECUTABLE`. A completion handler can test `options.output_type` against `EXECUTABLE` and return early when it is different. [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 1:11:40] [@jblow-2018-02-05-super-stream-sunday-launcher-box-2, 2:57:39]

```jai
if options.output_type != options.output_type.EXECUTABLE return;
```

## Threads and evaluation order

Each workspace has a thread of its own, separate from the compiler's worker-job threads. Workspaces compiled simultaneously are threaded relative to each other. Separate workspaces can be compiled in parallel. [@jblow-stream-2021-03-22-compiler-fixins, 2:30:10] [@jblow-stream-2020-07-23-programming-lets-compiler-fixing-problems, 1:48:25] [@valigo-2026-06-16-power-simplicity-jai, 0:03:29]

With the same seed, a compile of a single workspace always produces the same execution order. Accessing a workspace without acquiring its mutex is not synchronized. [@jblow-stream-2020-07-23-programming-lets-compiler-fixing-problems, 1:48:15] [@jblow-stream-2019-09-04-compiler-game-bug-divestment-program, 0:31:21]
