# The build system

Build options, targets, cross-compilation, linking, output files and compiler command-line options.

## Build files

A build file is written in Jai and is executed by the compiler during compilation, where it sets up and builds the program. [@reddit-2025-05-16-why-dont-jai-users-share-their-msn1uew] [@valigo-2025-10-19-test-runner-from-scratch-advanced, 2:47:30] A build file may import the `compiler` and `basic` modules. [@jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid, 2:04:42] The file `build.jai` describes the compilation process, and its contents are Jai code. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 1:41:33]

### Starting a build

The command that starts a build is shown below. [@jblow-stream-2023-07-12-treemap-viewer-part-3, 1:15:09]

```jai
jai build.jai
```

By convention, the procedure that configures a build is named `build`, but another name may be used if that same name is passed to the compile-time invocation. [@nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language, 0:33:25]

### Source marking and paths

Marking a source file passed to the compiler makes its ordinary statements run during compilation, and no executable is produced. [@unofficial-abner-coimbre-2019-01-11-0-jai-wednesday-intro, 0:45:18]

`add_build_file` accepts relative paths, provided the working directory is the expected one, and the working directory of the compiler is the one it was started in. [@jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead, 0:52:50] [@jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead, 0:53:08]

A build metaprogram must add the main program's build file before it calls `compiler_begin_intercept`, and only then wait for compiler messages. [@jblow-stream-2022-07-31-value-go-brrrrrrr, 0:13:41]

## Command-line options

A Jai command accepts any number of options, including none. [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:08:05] Options can be placed after the name of the source file. [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:08:38]

Release mode is chosen by putting `-- release` behind the source file name. [@jblow-stream-2021-11-21-cutting-down-trees, 2:05:46]

```jai
jai.exe c:/sokoban/src/first.jai -- release
```

### Individual options

With `-debug`, compile-time execution that crashes opens an interactive debugger. [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:12:55] `-debug4` lets the user step into the macro code behind certain `for` loops. [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:14:09] `-add` takes a string and inserts it into the program being built as code. [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:10:40]

With `-perf`, the compiler emits a summary of its work covering compile-time execution and polymorphism. [@jblow-clips-2026-10-03-jonathan-blow-cost-language-features, 0:01:00] The first pass reserves `-plug` for identifying plugins, so a plugin cannot take it as an argument. [@jblow-stream-2025-07-14-compiler-game-programming, 0:02:38]

`-import_dir` takes a directory name. [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 5:50:08] Each folder given with `-import_dir` is searched by `#import`. [@jblow-stream-2021-04-17-do-things-document-ship, 1:40:10]

`-seed` is accepted when a Jai file is compiled. [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 5:52:58]

Adding `verbose` makes the compiler report more about the metaprogramming it is carrying out. [@compiler-options-memory-2026-11-19-learning-jai-programming-episode-2, 1:00:20]

Passing `official_build` on the command line, or building in release mode, changes `force_crash_emails`. [@jblow-stream-2025-11-28-fast-travel, 3:36:56]

## Build system

The Jai compiler acts as the build system, so no separate tool such as make is required. [@unofficial-abner-coimbre-2019-01-11-0-jai-wednesday-intro, 0:35:52] A program's build is specified without dependence on external tools, so it works on another operating system wherever the compiler is available. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 0:31:39]

The build system is an interface that code running at compile time calls to choose compiler settings and input files. [@accu-conference-2019-04-18-jai-programming-language-what-can-we, 0:03:23] Build actions run during compilation, so the language can serve as build tooling at that stage. [@tsoding-daily-2026-09-07-parsing-xml-without-library-tsoding, 2:15:36] The build system can examine the program while it is being compiled. [@absolute-bajoding-2026-11-03-meta-programming-actually-useful, 0:00:37]

### Build scripts and build language

Build scripts use the language the program itself uses, which lets the two share code. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 1:24:32] Part of compilation can be a build script, which extends the compiler while it runs. [@tsoding-daily-2025-01-18-jai-situation-insane, 1:07:03]

The build language is a strongly typed imperative language that offers data structures, namespacing, and polymorphism. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 1:30:21]

## Workspaces

One build can open several workspaces, so debug and release executables can be produced concurrently. [@jblow-2016-03-04-demo-code-modification, 1:09:10] Compiling a single file on the command line creates one workspace automatically. [@jblow-stream-2020-03-17-super-stream-sunday-compiler-stuff, 0:16:18]

A workspace's build options include linker settings, and a callback can be given that runs the link command. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 2:36:04] A metaprogram can inspect functions only once the workspace's build options are configured correctly. [@jblow-stream-2026-06-15-game-graphics, 0:08:28]

## Build options

### Structures and setting

Build configuration is exposed through the `Build_Options` structures in `modules/Compiler/Compiler.jai`. [@jblow-stream-2022-07-06-bananas-resurrections, 2:55:03] Build options are set by the metaprogram, in ordinary code, instead of mainly by command-line switches. [@jblow-stream-2019-01-29-compiler-demo-small-features-improvements, 0:21:52] [@jblow-stream-2019-01-29-programming-slideshow-software-from-scratch, 0:18:34]

Detailed build settings go in the `Commonly_Propagated` struct inside the program, not into command-line flags. [@reddit-2023-02-10-transcript-december-2022-qa-j7ybhgn]

Build options choose between an executable and a library as output, and between a debug and a release build. [@jblow-stream-2019-01-29-libraries-discussion, 1:00:14] Arithmetic overflow checks can be enabled or disabled through build options. [@jblow-stream-2023-09-02-i-hate-x86-instruction-encoding, 3:15:14]

A workspace's compilation is governed by a `Build_Options` value passed to `set_build_options`. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 2:02:53] Options for a workspace have to be fixed before any source enters it, because compilation starts asynchronously once source is added. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 2:06:23] Changing options afterwards would make compilation inconsistent. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 0:41:49]

Changing `output_type` remains allowed after compilation starts, while most other build options cannot be changed by then. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 0:45:39] The following assignment shows such a change. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 0:45:39]

```jai
build_options.output_type=.NO_OUTPUT;
```

When `run host` has been selected, a later `set_build_options` call changes the host workspace's options and leaves the target workspace unchanged. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:05:34]

`get_build_options()` returns a value with a `backend` member, as in the following. [@jblow-stream-2022-07-25-lemonade-short-stream, 0:00:00]

```jai
defaults := get_build_options();
if defaults.backend == .X64 use_x64_backend = true;
```

### Settings during compilation

Build options can no longer be set during compilation, and the compiler directs callers to an overload accepting a `Build_Options` value. [@jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer, 1:24:30] Once the workspace has begun writing the executable, the options that were settable during compilation can no longer be changed. [@jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer, 1:46:22]

### Compiler module options

Compiler options can be assigned in code, through the Compiler module, rather than on the command line. [@gist-jai-compile-run-md-7bfa11a287] Compiler options are stored as fields of a structure that a workspace can adjust. [@tsoding-daily-2024-12-10-jai-ready-production, 0:34:44] Compiler options have to be assigned before `compiler_begin_intercept` is called. [@jblow-stream-2020-12-04-fix-game-improve-compiler-libraries, 2:12:20]

`Compiler.set_build_options_dc` takes an `append_linker_arguments` entry, and that entry appends arguments to the linker. [@jblow-stream-2022-01-01-making-value-people, 0:04:26]

```jai
Compiler.set_build_options_dc(. (append_linker_arguments=.["/SUBSYSTEM:windows", "/ENTRY:mainCRTStartup"]));
```

`set_build_options_dc` can turn build output off. [@jblow-stream-2021-11-21-changing-laws-universe, 3:47:17]

`set_code_generation_options` is a helper that adjusts compilation settings for a given build type. [@jblow-stream-2023-06-09-compilerrrrrr, 1:11:31]

```jai
set_code_generation_options :: (using build_options: *Build_Options, type: Optimization_Type, preserve_debug_info := false)
```

Setting `preserve_debug_info` to true keeps the program debuggable while it is optimized. [@jblow-stream-2023-06-09-compilerrrrrr, 1:11:31]

### Backends

Build options can select the x64 backend or the LLVM backend. [@jblow-2018-05-29-compiler-livestream-fixing-bugs-bug-list, 1:05:47]

### Module search

A build script can also supply directories that the compiler searches for modules. [@reddit-2023-09-05-jai-really-not-going-have-package-jz70ynq] `Build_Options.import_path` decides which modules may be imported, and local module paths placed at its front take precedence over built-in ones. [@valigo-2026-06-16-power-simplicity-jai, 0:10:42] Names from imported files go into the same scope. [@jblow-stream-2019-01-29-compiler-work-using-improvements, 1:53:00]

## Output

By default the compiler writes its output to a file named `output`. [@tsoding-daily-2021-12-18-we-need-faster-assembler, 0:13:08] An output path normally ends with a slash. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:01:42] The metaprogram itself selects the output path, rather than asking the compiler for one. [@jblow-stream-2019-01-29-short-pre-workday-livestream-custom-link, 2:36:05]

The compiler no longer emits C itself, and C source can be produced from a metaprogram. [@jblow-stream-2021-07-11-someday-we-will-have-created-enough, 0:29:09] Setting `.NO_OUTPUT` keeps the primary workspace from producing an executable. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 0:50:52]

```jai
.NO_OUTPUT; // No executable for the primary workspace.
```

### Output types

With `Build_Options.output_type.STATIC_LIBRARY`, the compiler creates a static library. [@jblow-stream-2021-07-30-harvey-dent-can-we-trust-him, 2:05:25] With `Build_Options.output_type.OBJECT_FILE`, the compiler builds object files without creating a library or executable, and the object files are passed to the metaprogram in messages. [@jblow-stream-2021-07-28-harvey-dent-can-we-trust-him-xjpdfu7zjyy, 1:40:21]

Setting `Build_Options.use_natvis_compatible_types` changes formatted debug output into a form that natvis can read. [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard-lnwkzb7vbk, 3:21:54] With `Build_Options.use_visual_studio_message_format`, messages in the Visual Studio format include column information. [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard-lnwkzb7vbk, 3:21:54]

## Linking

The compiler performs linking itself, but it still needs interfaces to external libraries. [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 4:34:41] Without a custom link command, linking uses the compiler's default method, and the compiler does not know where the Visual Studio library folders are. [@jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead, 0:10:10] Programs can be compiled without the Visual Studio library folders when a custom link command handles linking. [@jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead, 0:10:03]

Linking can be switched off with `#no_link`, which lets a program perform the link step itself. [@jblow-stream-2021-10-05-compiler-go-brrrrrrrr, 3:25:10]

### Custom link commands

A custom link command can take over linking entirely, replacing the default behaviour. [@jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer, 0:38:41] A custom link command depends on an external metaprogram. [@jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer, 0:40:04]

The `use_custom_link_command` member of `Build_Options` is false by default. [@jblow-stream-2019-01-29-short-pre-workday-livestream-custom-link-8c7zhwchkxo, 1:16:21]

```jai
use_custom_link_command := false;
```

A user program has no way to signal that it has finished its custom link commands. [@jblow-stream-2019-01-29-short-pre-workday-livestream-custom-link-8c7zhwchkxo, 0:35:51]

A custom link step can place binary data in a section the user picks, after which the symbol can be looked up at run time. [@jblow-stream-2019-10-01-modern-c, 4:36:25]

### Executables and dynamic linking

Jai generates dynamic executables by default. [@valigo-2025-02-27-opengl-loader-library-jai-from-scratch, 0:40:10] Static executables can also be produced. [@valigo-2025-02-27-opengl-loader-library-jai-from-scratch, 0:41:40]

For a program with no C calls, the linker could in principle be skipped, but that path is not yet implemented. [@jblow-stream-2021-11-16-perf, 2:28:01]

The compiler builds libraries and DLLs, and C code can call into Jai libraries. [@reddit-2019-07-27-compiler-progress-report-july-2019-ev5dseo] A running program can load dynamic link libraries. [@jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-1, 2:23:09]

During compilation, the compiler can load a DLL, call one of its functions, and use the result to initialize a constant. [@tsoding-daily-2026-04-04-raylib-from-jai, 2:10:32] Compile-time calls into a library need its static build as well as its dynamic one. [@tsoding-daily-2026-04-04-raylib-from-jai, 0:28:40]

## Build modes

A game's debug and release builds can differ in instruction count, because release builds omit checks such as bounds checks on arrays. [@jblow-stream-2021-03-22-making-gains, 1:49:51] Debug builds apply no optimizations. [@jblow-stream-2019-01-29-game-engine-programming-miqxnuvbz9i, 3:14:51] There are two debug builds, LLVM-based and x64-based. [@jblow-stream-2023-03-30-highlight-programming-language-q, 0:38:12]

Release mode turns on the complete set of Clang optimizations. [@reddit-2026-09-21-me-trying-explain-jai-my-friends-pb9mdge] Release builds inline heavily. [@x-2020-03-04-1235094153098170369]

In `Default_Metaprogram`, the release option turns off `Stack_Trace_Node` in the target program. [@jblow-stream-2021-06-21-morning-bugsnax, 0:03:38]

## Errors

Misspelled identifiers in build code are reported at compile time. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 1:32:29]

Running a file from the command line can produce printed output even though the compiler reports that the file lacks an entry point. [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 3:28:24]
