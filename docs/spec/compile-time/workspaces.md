# Workspaces

Creating, configuring and compiling workspaces.

## Workspace model

Compilation takes place inside a workspace, which is an isolated environment for compiling code. Each workspace holds one program, and the compiler does not sandbox the code compiled in it. Each workspace has its own imports, namespaces, types and build options. A value of type `Workspace` is an ID, not a structure.[1][2][3][4][5]

The compiler sets up a workspace whenever it handles a program file, even if the user never manages workspaces directly. Without an explicit choice, code is placed in one default workspace.[6][7][8][9]

## Isolation between workspaces

Workspaces are sealed from one another, so that compiling several of them in one compile-time process causes no interference. Code in one workspace cannot see the namespaces or imported modules of another workspace, and it cannot call a procedure defined in another workspace. Global data used by one workspace's code has no effect on the target program built in a different workspace. One workspace may have authority over another, allowing it to put things into that workspace.[10][11][12][13][14][15]

## Metaprograms and compile-time workspaces

During compilation, an extra workspace handles imports of host-side modules and is kept apart from the environment the target runs in. Compile-time executable code stays apart from runtime code because of workspaces. Setting a workspace to produce no output at all causes the compiler to treat it as a metaprogram.[16][17][18][19][20]

Target programs can be compiled in workspaces that a metaprogram creates. A metaprogram can create several workspaces, for example one for debug and another for release. Messages from sub-workspaces can reach the metaprogram through a pipeline.[21][22][23]

## Creating workspaces

Creating a workspace is a compile-time operation. Each workspace can stand for a distinct program or for a DLL. Tests can run from a workspace of their own. While an existing workspace is being compiled, code may create a further workspace.[24][25][26][27]

The result of `compiler_create_workspace` is checked with `!` to detect that creation failed. The example below creates a workspace, returns after printing a message when creation fails, and then sets the new workspace's build options.[28]

```jai
start_a_workspace :: (name: string) {
    w := compiler_create_workspace(name);
    if !w {
        print("Workspace creation failed for '%'.\n", name);
        return;
    }
    options := get_build_options(w);
    set_build_options(options, w);
}
```

## Build options and output type

Compiler procedures such as `set_build_options` take a workspace argument, and they set the build options of that workspace. The build options of the current workspace are returned by `get_build_options(get_current_workspace())`. A program that creates several workspaces can give each of them a separate instance of the build options struct. Options attached to a workspace govern the files compiled in it. Set another workspace's options before adding source to it. `output_executable_name` is a file name without a path separator; the folder goes in `output_path`. The example below passes a workspace to `set_build_options`.[29][30][31][32]

```jai
set_build_options(options, w);
```

A workspace's output type, stored in its build options, decides what the workspace produces, and the default is an executable. Setting it to `.NO_OUTPUT` compiles the workspace without an executable, while its code still runs at compile time. The example below sets a workspace's output type to `.NO_OUTPUT`.[33][34][35]

```jai
options.output_type = .NO_OUTPUT;
```

## Adding source files

A build script adds source to a workspace with `add_build_file` or `add_build_string`, and the added code is compiled with the workspace's options. A workspace may be configured in advance with the target, its options and its initial files.[36][37][38][39][40][41]

## Completion and messages

A workspace completes when its program has finished compiling. The completion message arrives after the workspace's output has been written, and it marks a defined point where a program-wide audit can run. The compiler starts compiling files as they are added to a workspace and sends messages about them. One metaprogram can receive messages about several workspaces. A program can use these messages to detect the moment a workspace finishes.[42][43][44][45][46]

Build status can be switched to failed by a program, for instance when a compiler error arises. It can be switched back to okay when the program recovers from the error or decides to ignore it.[47]

## Threads and memory

A workspace runs on its own thread, independent of the compiler's worker-job threads. Distinct workspaces may be compiled at the same time.[48][49]

Syntax trees and other memory that the compiler hands to a metaprogram stay valid.[50]

[1]: @valigo-2026-06-16-power-simplicity-jai 0:02:55
[2]: @jblow-stream-2021-04-16-default-metaparty 0:32:40
[3]: @jblow-stream-2019-01-29-programming-slideshow-software-from-scratch-0qdfsluqkv0 0:18:03
[4]: @valigo-2026-06-16-power-simplicity-jai 0:03:29
[5]: @tsoding-daily-2022-06-27-custom-hot-reloading-jai 0:18:48
[6]: @unofficial-abner-coimbre-2019-01-11-2-jai-wednesday-workspaces 0:23:24
[7]: @unofficial-abner-coimbre-2019-01-11-2-jai-wednesday-workspaces 0:26:23
[8]: @unofficial-abner-coimbre-2019-01-11-1-jai-wednesday-language-basics 1:08:28
[9]: @jblow-2015-10-15-demo-self-browsing-code-compiler-message 1:22:31
[10]: @jblow-2017-01-25-livestream-compiler-refactoring-cleanup 2:37:17
[11]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one 1:55:12
[12]: @jblow-stream-2019-09-04-compiler-restructuration 0:35:11
[13]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one 1:57:08
[14]: @jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen 2:29:45
[15]: @jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen 2:29:50
[16]: @jblow-stream-2024-11-06-compiler-q-september-2024 0:34:11
[17]: @jblow-clips-2026-10-23-jonathan-blow-what-jai-needs-before 0:06:16
[18]: @jblow-stream-2023-02-18-compiler-q-people 0:12:40
[19]: @jblow-2022-12-21-programming-language-q-december-2022 0:04:42
[20]: @jblow-stream-2019-09-04-compiler-game-bug-divestment-program 1:23:44
[21]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec 1:48:30
[22]: @nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language 0:33:07
[23]: @jblow-stream-2020-12-03-programming-3 1:27:08
[24]: @kevin-finn-2021-08-04-implementing-hot-reloading-web-server-jai 0:11:47
[25]: @jblow-stream-2019-09-04-compiler-restructuration 0:29:29
[26]: @valigo-2025-01-17-releasing-else-return-macros-today 0:32:28
[27]: @unofficial-abner-coimbre-2019-01-11-2-jai-wednesday-workspaces 0:26:08
[28]: @jblow-stream-2025-11-28-fast-travel 3:36:56
[29]: @raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation 4:47:26
[30]: @raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation 4:47:17
[31]: @unofficial-abner-coimbre-2019-01-11-0-jai-wednesday-intro 0:51:53
[32]: @unofficial-abner-coimbre-2019-01-11-0-jai-wednesday-intro 0:45:43
[33]: @jblow-stream-2021-03-22-metaprogram-stuff 2:04:19
[34]: @jblow-stream-delivering-value-people 1:47:01
[35]: @jblow-2016-03-04-demo-code-modification 0:30:53
[36]: @unofficial-abner-coimbre-2019-01-11-0-jai-wednesday-intro 0:45:29
[37]: @unofficial-abner-coimbre-2019-01-11-0-jai-wednesday-intro 0:45:53
[38]: @tsoding-daily-2026-06-13-ctags-vs-etags 0:26:36
[39]: @tsoding-daily-2026-06-13-ctags-vs-etags 0:17:33
[40]: @tsoding-daily-2026-04-04-raylib-from-jai 0:16:13
[41]: @tsoding-daily-2026-04-04-raylib-from-jai 0:16:28
[42]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one 2:33:17
[43]: @jblow-2015-10-15-demo-self-browsing-code-compiler-message 1:07:44
[44]: @jblow-2015-10-15-demo-self-browsing-code-compiler-message 1:23:35
[45]: @jblow-stream-2019-09-04-compiler-game-bug-divestment-program-qh0e7yvpss 0:24:25
[46]: @unofficial-abner-coimbre-2019-01-11-2-jai-wednesday-workspaces 0:55:06
[47]: @kevin-finn-2021-08-04-implementing-hot-reloading-web-server-jai 0:37:28
[48]: @jblow-stream-2021-03-22-compiler-fixins 2:30:10
[49]: @jblow-2015-10-15-demo-self-browsing-code-compiler-message 0:03:49
[50]: @raphael-luba-2026-05-14-jai-bindings-generator-episode-69-105 3:06:50
