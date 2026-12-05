# Workspaces

Creating, configuring and compiling workspaces.

## Overview

A workspace is a separate, isolated area in which code is compiled. [@valigo-2026-06-16-power-simplicity-jai, 0:02:55] The `workspace` type is an ID rather than a structure. [@tsoding-daily-2022-06-27-custom-hot-reloading-jai, 0:18:48] Each workspace has independent imports, namespaces, types and build options, and the compiler can compile workspaces in parallel. [@valigo-2026-06-16-power-simplicity-jai, 0:03:29] The compiler can create several workspaces, each one standing for its own program or DLL. [@jblow-stream-2019-09-04-compiler-restructuration, 0:29:29]

## Creating workspaces

Workspace creation takes place at compile time. [@kevin-finn-2021-08-04-implementing-hot-reloading-web-server-jai, 0:11:47] Without any user-created workspace, the compiler supplies one on its own. [@unofficial-abner-coimbre-2019-01-11-1-jai-wednesday-language-basics, 1:08:28] Handling a program file causes the compiler to set up a workspace for it. [@unofficial-abner-coimbre-2019-01-11-2-jai-wednesday-workspaces, 0:23:24]

`compiler_create_workspace` takes a name and returns the new workspace. [@jblow-stream-2025-11-28-fast-travel, 3:36:56]

## Build options

Compiler procedures, including `set_build_options`, accept a workspace argument that selects the workspace whose build options they set. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:47:26]

```jai
set_build_options(options, p.workspace);
```

Passing `get_current_workspace()` to `get_build_options` returns the build options of the current workspace. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:47:17]

```jai
get_build_options(get_current_workspace());
```

Build options set on a workspace apply to every file compiled within it. [@unofficial-abner-coimbre-2019-01-11-0-jai-wednesday-intro, 0:45:43] A program that creates several workspaces can give each one an independent duplicate of the build options structure. [@unofficial-abner-coimbre-2019-01-11-0-jai-wednesday-intro, 0:51:53]

## Output

By default, a workspace's build output is an executable. [@jblow-stream-2021-03-22-metaprogram-stuff, 2:04:19] A workspace compiles without producing an executable when `options.output_type` is set to `.NO_OUTPUT` or when it is created without an executable name. [@jblow-stream-2021-06-29-delivering-value-people, 1:47:01] [@jblow-2016-03-04-demo-code-modification, 0:30:53]

```jai
options.output_type = .NO_OUTPUT;
```

## Completion and messages

A workspace is complete once its program has finished compiling. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 2:33:17] The `complete_workspace` procedure returns without processing when the output type is not `EXECUTABLE`. [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 1:11:40]

The compiler sends a completion message before the executable is created, at a point where a program-wide audit can run. [@jblow-2015-10-15-demo-self-browsing-code-compiler-message, 1:07:44] A program can mark a workspace as failed when a compiler error occurs, and mark it okay again if it recovers or ignores the error. [@kevin-finn-2021-08-04-implementing-hot-reloading-web-server-jai, 0:37:28]

The compiler messaging system is one-to-many, so a single listener may receive messages from several workspaces. [@jblow-stream-2019-09-04-compiler-game-bug-divestment-program-qh0e7yvpss, 0:24:25]

## Source files and build scripts

A workspace can be set up with a target program, options and starting files. [@tsoding-daily-2026-06-13-ctags-vs-etags, 0:26:36] Files and strings can be added to a workspace during compilation, and the workspace then produces a library or an executable. [@tsoding-daily-2026-06-13-ctags-vs-etags, 0:22:46] [@tsoding-daily-2026-04-04-raylib-from-jai, 0:16:13]

A build script can add other code or libraries to a workspace, and can create a further workspace for the target program alongside the one that runs the script. [@unofficial-abner-coimbre-2019-01-11-0-jai-wednesday-intro, 0:45:29] [@tsoding-daily-2026-06-13-ctags-vs-etags, 0:17:33] Once the build script has returned, the compiler runs an added Jai file on its own thread with the workspace's options. [@unofficial-abner-coimbre-2019-01-11-0-jai-wednesday-intro, 0:45:53]

## Isolation

Each workspace is a separate program, and workspaces are fully isolated from each other. [@jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen, 2:29:45] Namespaces and imported modules in one workspace are not visible from another. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 1:55:12] Global data and imports used by one workspace have no effect on a target program compiled in another. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 1:57:08]

A procedure in one workspace cannot be called directly from another. [@jblow-stream-2019-09-04-compiler-restructuration, 0:35:11] One workspace may have authority to add things to another workspace. [@jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen, 2:29:50]

## Threading and ordering

Each workspace runs on its own thread, independent of the compiler's worker-job threads. [@jblow-stream-2021-03-22-compiler-fixins, 2:30:10] Workspaces compiling at the same time are threaded relative to one another. [@jblow-stream-2020-07-23-programming-lets-compiler-fixing-problems, 1:48:25] A compile that uses a single workspace has a deterministic execution order for a given seed. [@jblow-stream-2020-07-23-programming-lets-compiler-fixing-problems, 1:48:15]

## Metaprograms

A workspace configured to produce no executable, library or other output is treated as a metaprogram. [@jblow-stream-2019-09-04-compiler-game-bug-divestment-program, 1:23:44] Target programs are compiled inside workspaces that a metaprogram creates. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 1:48:30] Several workspaces created from one metaprogram may each build a different variant. [@nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language, 0:33:07] A metaprogram's workspace is isolated and may examine another program's workspace while dependencies resolve. [@jblow-stream-2019-09-04-compiler-restructuration, 0:29:36]

## Compile-time workspace

At compile time, the compiler provides an additional workspace for importing host-side modules. [@jblow-clips-2026-10-23-jonathan-blow-what-jai-needs-before, 0:06:16] [@jblow-stream-2024-11-06-compiler-q-september-2024, 0:34:11] Workspaces keep compile-time executable code apart from runtime code. [@jblow-2022-12-21-programming-language-q-december-2022, 0:04:42] Compiler work happens in a workspace, and code determines when that work runs. [@unofficial-abner-coimbre-2019-01-11-0-jai-wednesday-intro, 0:39:44]

### Subsystems

A workspace exposes the parser, the bytecode generator, the bytecode runner and the backend as subsystems. [@unofficial-abner-coimbre-2019-01-11-2-jai-wednesday-workspaces, 0:34:09] A user-controlled workspace can stop after parsing, or run the bytecode runner and the backend as separate steps. [@unofficial-abner-coimbre-2019-01-11-2-jai-wednesday-workspaces, 0:34:51] A user can request that the parser rerun a phase after new code is generated during compile-time metaprogramming. [@unofficial-abner-coimbre-2019-01-11-2-jai-wednesday-workspaces, 0:35:03] Code being compiled in one workspace may create a further workspace. [@unofficial-abner-coimbre-2019-01-11-2-jai-wednesday-workspaces, 0:26:08]

## Memory

Memory handed to a metaprogram stays usable, since the compiler preserves each workspace's syntax trees and remaining allocations. [@raphael-luba-2026-05-14-jai-bindings-generator-episode-69-105, 3:06:50]
