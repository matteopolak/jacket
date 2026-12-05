# The build system

Build options, targets, cross-compilation, linking, output files and compiler command-line options.

## Build files

A build file is ordinary Jai code that runs at compile time and sets up how the program is built. Procedural Jai code can serve as the build script for a program, and a build file can import `compiler` and `basic`. [@reddit-2025-05-16-why-dont-jai-users-share-their-msn1uew] [@valigo-2025-10-19-test-runner-from-scratch-advanced, 2:47:30] [@valigo-2026-11-27-it-doesnt-have-be-this-bad, 0:07:31] [@jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid, 2:04:42]

Build code is written in the language used for the main program, so code can be reused between the two. The language used for build code is strongly typed and imperative, and it offers polymorphism, namespacing and data structures. A misspelled identifier in build code is reported at compile time. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 1:30:21] [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 1:32:29] [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 1:24:32]

The compiler performs the build itself, and no separate tool, make included, is needed. The build system is an API that a compile-time function calls to set compiler settings and choose the files to compile. A build description depends on no outside tools, so it can be used on another operating system wherever the compiler is available. The build system can also inspect the program while it is being compiled. [@unofficial-abner-coimbre-2019-01-11-0-jai-wednesday-intro, 0:35:52] [@accu-conference-2019-04-18-jai-programming-language-what-can-we, 0:03:23] [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 0:31:39] [@absolute-bajoding-2026-11-03-meta-programming-actually-useful, 0:00:37]

### Starting a build

The compile-time procedure that builds a program is conventionally named `build`, but a different name is allowed when the compile-time invocation is given that name. A build is started with the `jai` command applied to `build.jai`, which is Jai source that lays out how compilation proceeds. [@nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language, 0:33:25] [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 1:41:33] [@jblow-stream-2023-07-12-treemap-viewer-part-3, 1:15:09]

```jai
jai build.jai
```

### Working directory

The working directory of the compiler is the place it was launched from. Relative paths given to `add_build_file` depend on the compiler being started from the expected directory. [@jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead, 0:53:08] [@jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead, 0:52:50]

### Build scripts

A build script can be woven into the compilation and extend the compiler during compilation. A file given to the compiler can be marked so that its regular code runs at compile time and no executable is produced. [@tsoding-daily-2025-01-18-jai-situation-insane, 1:07:03] [@unofficial-abner-coimbre-2019-01-11-0-jai-wednesday-intro, 0:45:18]

## Command-line options

A Jai command may hold none or several options, and options may follow the source file name. The beta of the compiler accepts only a very small set of command-line options, so build settings are chosen in the metaprogram instead. [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:08:05] [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:08:38] [@jblow-clips-2026-11-25-jonathan-blow-why-c-javascript-get, 0:13:34] [@jblow-stream-2019-01-29-compiler-demo-small-features-improvements, 0:21:52]

The `-debug` option starts an interactive debugger when compile-time execution crashes. The `-debug4` option lets a user step into the macro code behind certain `for` loops. The `-add` option takes one string argument and inserts it into the target program as code. The verbose option reports additional detail on the metaprogramming the compiler carries out. [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:12:55] [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:14:09] [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:10:40] [@compiler-options-memory-2026-11-19-learning-jai-programming-episode-2, 1:00:20]

The compiler accepts `-seed` when a Jai file is compiled. A plugin cannot pass `-plug` as one of its own arguments, since the first pass treats that flag as the way plugins are identified. The `-output_path` option, followed by a directory path, sets the output directory. [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 5:52:58] [@jblow-stream-2025-07-14-compiler-game-programming, 0:02:38] [@gist-tasks-json-7cb1413b21]

```jai
jai main.jai -output_path out
```

## Build options

Compiler options are set in ordinary Jai code rather than as command-line arguments, through the `Build_Options` structure that the Compiler module defines. Each compilation option is a field of that structure, and a workspace lets those fields be adjusted. A `Build_Options` value is filled in field by field and passed to `set_build_options`, which applies it to a workspace. [@gist-jai-compile-run-md-7bfa11a287] [@jblow-stream-2019-01-29-compiler-demo-small-features-improvements, 0:21:52] [@jblow-stream-2019-01-29-programming-slideshow-software-from-scratch-0qdfsluqkv0, 0:18:34] [@jblow-stream-2022-07-06-bananas-resurrections, 2:55:03] [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 2:02:53] [@jblow-stream-2022-07-31-value-go-brrrrrrr, 0:12:57]

```jai
build_options.output_type = .EXECUTABLE;
build_options.output_executable_name = executable;
build_options.output_path = output_path;
set_options(*build_options);
workspace := compiler_create_workspace("Main");
set_build_options(build_options, workspace);
```

### Timing of changes

Build options must be assigned before any source is given to a workspace, since compilation starts asynchronously once source arrives. Compiler options also have to be in place before `compiler_begin_intercept` is called. The compiler rejects build option changes made after build strings are added to a workspace. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 2:06:23] [@jblow-stream-2020-12-04-fix-game-improve-compiler-libraries, 2:12:20] [@jblow-stream-2021-04-16-default-metaparty, 1:28:21]

After a workspace begins writing its executable, build options that code set during compilation cannot be changed. Changing `output_type` remains allowed after compilation starts, although most other options cannot be changed then, because the result would be inconsistent. [@jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer, 1:46:22] [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 0:45:39]

```jai
build_options.output_type=.NO_OUTPUT;
```

### Error messages and debug output

Setting `Build_Options.use_natvis_compatible_types` changes formatted debug output into a shape that natvis can read. Setting `Build_Options.use_visual_studio_message_format` makes the compiler include column information in messages in the Visual Studio format. [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard, 3:21:54]

A `Build_Options` value has a `shorten_filenames_in_error_messages` field, which can be set to `true`. Setting that field to `true` shortens filenames in error messages. [@gist-jai-compile-run-md-7bfa11a287]

```jai
options.shorten_filenames_in_error_messages = true;
```

## Workspaces

A command-line compile of one file creates a single workspace automatically. A build can start several workspaces at the same time. A build procedure can make its own build options produce no executable, and it can create another workspace. [@jblow-stream-2020-03-17-super-stream-sunday-compiler-stuff, 0:16:18] [@jblow-2016-03-04-demo-code-modification, 1:09:10] [@jblow-2015-10-15-demo-self-browsing-code-compiler-message, 0:23:02]

A metaprogram adds the main program's build file first, and only afterward calls `compiler_begin_intercept` to wait for messages from the compiler. A metaprogram sets its build configuration in the way ordinary build code does. When `run host` has been selected, a later call to `set_build_options` applies to the host workspace, not to the target. [@jblow-stream-2022-07-31-value-go-brrrrrrr, 0:13:41] [@jblow-clips-2026-11-25-jonathan-blow-why-c-javascript-get, 0:10:09] [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:05:34]

The current build options of a workspace can be retrieved, and new options can be specified for that same workspace. A metaprogram can inspect functions only when the workspace's build options are configured correctly. [@tsoding-daily-2026-04-04-raylib-from-jai, 0:15:30] [@jblow-stream-2026-06-15-game-graphics, 0:08:28]

## Output

Build options choose between an executable and a library as the output, and between debug and release builds. Setting `Build_Options.output_type.STATIC_LIBRARY` makes the compiler create a static library. Setting `Build_Options.output_type.OBJECT_FILE` makes the compiler build object files without creating a library or executable. The object files are handed to the metaprogram through compiler messages. [@jblow-stream-2019-01-29-libraries-discussion, 1:00:14] [@jblow-stream-2021-07-30-harvey-dent-can-we-trust-him, 2:05:25] [@jblow-stream-2021-07-28-harvey-dent-can-we-trust-him-xjpdfu7zjyy, 1:40:21]

`.NO_OUTPUT` makes the primary workspace skip producing an executable. Code running at compile time may change the build options so that no output is requested. Calling `set_build_options_dc` with `do_output=false` sets build output to none. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 0:50:52] [@unofficial-abner-coimbre-2019-01-11-2-jai-wednesday-workspaces, 0:19:37] [@jblow-stream-2021-11-21-changing-laws-universe, 3:47:17]

By default the compiler writes its output under the name `output`. The executable name is set with `output_executable_name`, and a value containing directory separators is rejected. The target directory is chosen with `output_path`, which is usually written with a trailing slash. [@tsoding-daily-2021-12-18-we-need-faster-assembler, 0:13:08] [@jblow-stream-2022-07-07-bananas-resurrections, 0:52:25] [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:01:42] [@jblow-stream-2022-07-07-bananas-resurrections, 1:20:08]

```jai
dc.output_path = "run";
```

## Backends

The build options can select the x64 backend or the LLVM backend. They also include backend-specific optimization settings, among them options that control which optimizations the LLVM backend may apply. The compiler does not output C directly, and C output is produced by a metaprogram. The build options include a `backend` field, which `get_build_options()` returns. [@jblow-2018-05-29-compiler-livestream-fixing-bugs-bug-list, 1:05:47] [@jblow-2018-05-29-compiler-livestream-fixing-bugs-bug-list, 1:05:42] [@jblow-stream-2019-01-29-libraries-discussion, 1:00:31] [@jblow-stream-2021-07-11-someday-we-will-have-created-enough, 0:29:09] [@jblow-stream-2022-07-25-lemonade-short-stream, 0:00:00]

```jai
defaults := get_build_options();
if defaults.backend == .X64 use_x64_backend = true;
```

## Debug and release builds

The language has two debug builds, one that uses the LLVM backend and one that uses the x64 backend. A debug build applies no optimizations. Behaviour of the compiler may differ between its debug and release builds. [@jblow-stream-2023-03-30-highlight-programming-language-q, 0:38:12] [@jblow-stream-2019-01-29-game-engine-programming-miqxnuvbz9i, 3:14:51] [@jblow-2020-11-30-making-big-change-without-breaking-program, 2:02:55]

Release mode enables the complete Clang optimization set. Release mode is selected by writing `-- release` after the source file name. [@reddit-2026-09-21-me-trying-explain-jai-my-friends-pb9mdge] [@jblow-stream-cutting-down-trees, 2:05:46]

```jai
jai.exe c:/sokoban/src/first.jai -- release
```

Release builds do not include checks such as those for array bounds. Arithmetic overflow checks can be enabled or disabled through build options. [@jblow-stream-2021-03-22-making-gains, 1:49:51] [@jblow-stream-2023-09-02-i-hate-x86-instruction-encoding, 3:15:14]

## Linking

`Build_Options.use_custom_link_command` defaults to `false`. Workspace build options expose the linker options and allow a callback to perform the link step. Passing `append_linker_arguments` to `Compiler.set_build_options_dc` appends arguments to the linker command. [@jblow-stream-2019-01-29-short-pre-workday-livestream-custom-link, 1:16:21] [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 2:36:04] [@jblow-stream-2022-01-01-making-value-people, 0:04:26]

```jai
Compiler.set_build_options_dc(. (append_linker_arguments=.["/SUBSYSTEM:windows", "/ENTRY:mainCRTStartup"]));
```

## Module search paths

A build script can also add paths that the compiler searches for modules. `Build_Options.import_path` lets a build decide which modules may be imported, and local module paths prepended to it take priority over built-in modules. Imported files add their names to one common scope. The `-import_dir` option, followed by a directory name, adds that folder to the folders searched by `#import`. [@reddit-2023-09-05-jai-really-not-going-have-package-jz70ynq] [@valigo-2026-06-16-power-simplicity-jai, 0:10:42] [@jblow-stream-2019-01-29-compiler-work-using-improvements, 1:53:00] [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 5:50:08] [@jblow-stream-2021-04-17-do-things-document-ship, 1:40:10]

```jai
jai.exe server/sokoban.jai-llvm-release -import_dir Local_Modules
```
