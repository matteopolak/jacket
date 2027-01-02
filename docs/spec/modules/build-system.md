# The build system

A Jai program is built by Jai code that runs at compile time and sets the options, files and link step of the build.

[Targets and platforms](targets.md) covers cross-compilation.

## Build files

A build file is ordinary Jai source that the compiler executes during compilation, and it configures and builds the program. It may import `Compiler` and `Basic`. The build language is strongly typed and imperative, and it provides data structures alongside polymorphism and namespacing.[1][2][3][4]

The build file and the main program are written in the same language, and code can be shared between them. Misspelled identifiers in the build language are reported at compile time. A file added to a workspace is compiled while the build file carries on.[5][6][7]

## Building a program

A build procedure is conventionally named `build` and run with `#run`, although the name is only a convention. A program is built by passing its build file to the compiler.[8][9]

```jai
jai build.jai
```

No separate build tool is needed, because the compiler performs the build itself. Every piece of information the build requires lives in the program's source, so a build has no dependencies on external tools and works on another operating system wherever the compiler is available. Builds can be directed from inside the language.[10][11][12][13]

A build file may use relative paths with `add_build_file`, provided the working directory is the directory it expects. While a build file is compiled, its `#run` code works in the folder that holds that file, wherever the compiler was started.[14][15]

## Build procedure

Within the build procedure, the build options can be set so that no executable is produced, and a further workspace can be created. Compile-time code may change the build options so that the compiler produces no output, and a program can run its code during compilation and produce no executable.[16][17][18]

The build system is an API that a procedure running at compile time calls to set compiler settings and choose the files to compile. A build script can take part in compilation and extend the compiler while it runs, and it can inspect the program while that program is being compiled.[19][20][21]

## Build options

Build configuration is represented by `Build_Options`, which is defined in the `Compiler` module. Each compilation option is a field of that structure, and a workspace is used to adjust those fields. The current build options of a workspace can be read back and then assigned to that same workspace.[22][23][24]

Build options include a `backend` field, `.LLVM` or `.X64`, and settings that determine which optimizations the LLVM backend runs.[25][26][27][28][29] They also determine whether arithmetic overflow checks are performed.[30]

Build options are set in ordinary code, so a program can choose its output settings while it compiles, without a separate metaprogram, and a metaprogram sets options in the same way.[31][32][33][34]

The `Compiler` module supplies settings that would otherwise be given as command-line arguments. `Build_Options.Commonly_Propagated` holds the settings that `copy_commonly_propagated_fields` copies from one options value to another.[35]

## Setting build options

`set_build_options` applies a `Build_Options` value to a [workspace](../compile-time/workspaces.md), and that value controls how compilation in the workspace proceeds. Options must be settled before any source is added to a workspace, and before any call to `compiler_begin_intercept`. Adding source starts compilation asynchronously, so changing options afterward would leave the compilation inconsistent.[36][37][38][39]

A build metaprogram that watches a workspace calls `compiler_begin_intercept` before it adds the source, and then waits for [messages](../compile-time/messages.md) from the compiler.[40] `set_build_options` cannot be called on a workspace that already has source.[41]

For the workspace that is being compiled, `set_build_options_dc` changes the few options that can still change.[42]

## Workspaces

When a single file is passed on the command line, the compiler creates one workspace by itself. A build may start several workspaces at the same time.[43][44]

## Output

The `output_type` build option selects the kind of output. `Build_Options.output_type.STATIC_LIBRARY` makes the compiler produce a static library. `Build_Options.output_type.OBJECT_FILE` makes it build object files and stop before creating a library or executable, and it sends those object files to the metaprogram as messages. The compiler does not produce C output directly, although C output can be created through a metaprogram.[45][46][47]

The `output_executable_name` build option gives the name of the executable. The compiler refuses a name that includes directory separators, and the directory is given through `output_path` instead. When no name is given, the compiler writes its output under the filename `output`.[48][49][50][51][52]

```jai fragment
options.output_path = "run";
```

Once a workspace has source, only the options in `Build_Options_During_Compile` can change, through `set_build_options_dc`, and not after the compiler has started writing the executable.[53][54] Setting `output_type` to `.NO_OUTPUT` means a workspace produces no executable.[55] To produce one in another workspace, set the output options and apply them before adding source.[56]

```jai fragment
options := get_build_options();
options.output_type = .EXECUTABLE;
options.output_executable_name = executable;
options.output_path = output_path;
workspace := compiler_create_workspace("Main");
set_build_options(options, workspace);
```

## Linking

The compiler links the program itself, and calls into an external library need declarations of its procedures. To do the linking yourself, use a custom link command.[57][58][59]

Workspace build options expose the linker options and permit a callback that performs the link step. The `use_custom_link_command` field defaults to `false`. `set_build_options_dc` accepts `append_linker_arguments`, which appends linker arguments.[60][61][62]

Fields a `set_build_options_dc` call leaves out keep the defaults of the workspace's own options: output is written and the executable gets its platform extension.

```jai
set_build_options_dc(.{append_linker_arguments = .["/SUBSYSTEM:windows", "/ENTRY:mainCRTStartup"]});
```

### Custom link commands

A custom link command takes over from the default linking and fully controls the link step, and setting one up takes a metaprogram.[63][64]

When no custom link command is given, default linking is used, and on Windows it finds an installed Visual Studio and its library folders itself. With a custom link command providing the linking, programs compile without needing Visual Studio folders.[65][66]

A custom link step can place binary data into a chosen section, after which the program can look up the symbol at runtime. A metaprogram tells the compiler that its link command is done with `compiler_custom_link_command_is_complete`.[67][68]

## Executables and libraries

By default the compiler produces a dynamically linked executable.[69][70]

Libraries and DLLs can be produced by the compiler, and a Jai library may be invoked from C code. A program can load dynamic link libraries while it runs.[71][72]

While compiling, the compiler can load a DLL, invoke one of its procedures and use the returned value to initialize a constant. Invoking a library routine during compilation requires a dynamic build of that library.[73][74]

## Diagnostics

`Build_Options.use_natvis_compatible_types` changes formatted debug output so that natvis can process it. The Visual Studio message format includes column information. The compiler reports statistics for each workspace build, including the number of lexer lines processed, the front-end time and the compiler time. A `Build_Options` value has a `shorten_filenames_in_error_messages` field that can be set to `true`.[75][76][56]

```jai
options.shorten_filenames_in_error_messages = true;
```

## Module search paths

`get_build_options().import_path` lists the folders `#import` searches, in order: the `modules` folder next to the main file, the `-import_dir` folders, then the standard library. Through `Build_Options.import_path`, a build controls the modules that can be imported, and local module paths placed at the front take precedence over built-in modules. A build script can also register module directories for the compiler to use. The `-import_dir` option takes a directory name, and that directory is added to the folders searched by `#import`.[77][78][79][80]

```jai
jai server/sokoban.jai -import_dir Local_Modules
```

## Debug and release builds

The kind of output (executable or library) and the build mode (debug or release) are both chosen through build options. A debug build can use either the x64 backend or LLVM, and it performs no optimizations.[81][82][83]

Debug and release builds may behave differently, because release mode leaves out checks such as the ones that test array bounds. Arguments written after a lone `-` on the command line go to the build file, which reads them from `compile_time_command_line` in the build options, so a build file can choose a release build from an argument such as `release`. The options `-o` and `-od` select optimized builds directly.[84][85][86]

```jai
jai first.jai - release
```

## Command-line options

Options may come before or after the source file, and `-help` lists them. An option the compiler does not know is an error.[87][88] The `-verbose` option says what the compiler is doing.[89][90] The `-add` option takes a string and compiles it into the target program as code, and `-output_path` takes the directory the executable is written to.[91][92]

```sh
jai main.jai -output_path out
```

## Extensions

[Build system extensions](../extensions/build-system-extensions.md): code generators and options.

[1]: @valigo-2025-10-19-test-runner-from-scratch-advanced 2:47:30
[2]: @jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid 2:04:42
[3]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one 1:30:21
[4]: @reddit-2025-05-16-why-dont-jai-users-share-their-msn1uew
[5]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one 1:24:32
[6]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one 1:32:29
[7]: @jblow-2015-02-12-q-after-run-time-type-info 0:24:23
[8]: @nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language 0:33:25
[9]: @jblow-stream-2023-07-12-treemap-viewer-part-3 1:15:09
[10]: @unofficial-abner-coimbre-2019-01-11-0-jai-wednesday-intro 0:35:52
[11]: @hn-2022-11-23-porting-58k-lines-d-c-jai-33724172
[12]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one 0:31:39
[13]: @writing-my-first-2026-11-18-learning-jai-programming-episode-1 0:18:49
[14]: @jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead 0:52:50
[15]: @jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead 0:53:08
[16]: @jblow-2015-10-15-demo-self-browsing-code-compiler-message 0:23:02
[17]: @unofficial-abner-coimbre-2019-01-11-2-jai-wednesday-workspaces 0:19:37
[18]: @unofficial-abner-coimbre-2019-01-11-0-jai-wednesday-intro 0:45:18
[19]: @accu-conference-2019-04-18-jai-programming-language-what-can-we 0:03:23
[20]: @tsoding-daily-2025-01-18-jai-situation-insane 1:07:03
[21]: @absolute-bajoding-2026-11-03-meta-programming-actually-useful 0:00:37
[22]: @jblow-stream-2022-07-06-bananas-resurrections 2:55:03
[23]: @tsoding-daily-2024-12-10-jai-ready-production 0:34:44
[24]: @tsoding-daily-2026-04-04-raylib-from-jai 0:15:30
[25]: @jblow-2016-09-29-demo-llvm-back-end-speed-overview 0:06:07
[26]: @jblow-2018-05-29-compiler-livestream-fixing-bugs-bug-list 1:05:47
[27]: @jblow-2018-05-29-compiler-livestream-fixing-bugs-bug-list 1:05:42
[28]: @jblow-stream-2023-09-02-i-hate-x86-instruction-encoding 3:15:14
[29]: @jblow-stream-2022-07-25-lemonade-short-stream 0:00:00
[30]: @jblow-stream-2019-01-29-libraries-discussion 1:00:31
[31]: @jblow-stream-2019-01-29-programming-slideshow-software-from-scratch-0qdfsluqkv0 0:18:34
[32]: @jblow-stream-2019-01-29-compiler-demo-small-features-improvements 0:21:52
[33]: @jblow-stream-2022-07-31-value-go-brrrrrrr 0:12:57
[34]: @jblow-clips-2026-11-25-jonathan-blow-why-c-javascript-get 0:10:09
[35]: @reddit-2023-02-10-transcript-december-2022-qa-j7ybhgn
[36]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one 2:02:53
[37]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one 2:06:23
[38]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one 0:41:49
[39]: @jblow-stream-2020-12-04-fix-game-improve-compiler-libraries 2:12:20
[40]: @jblow-stream-2022-07-31-value-go-brrrrrrr 0:13:41
[41]: @jblow-stream-2021-04-16-default-metaparty 1:28:21
[42]: @jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer 3:45:37
[43]: @jblow-stream-2020-03-17-super-stream-sunday-compiler-stuff 0:16:18
[44]: @jblow-2016-03-04-demo-code-modification 1:09:10
[45]: @jblow-stream-2021-07-30-harvey-dent-can-we-trust-him 2:05:25
[46]: @jblow-stream-2021-07-28-harvey-dent-can-we-trust-him-xjpdfu7zjyy 1:40:21
[47]: @jblow-stream-2021-07-11-someday-we-will-have-created-enough 0:29:09
[48]: @jblow-stream-2022-07-07-bananas-resurrections 0:52:25
[49]: @raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation 4:01:42
[50]: @tsoding-daily-2021-12-18-we-need-faster-assembler 0:13:08
[51]: @unofficial-abner-coimbre-2019-01-11-0-jai-wednesday-intro 0:46:24
[52]: @jblow-stream-2022-07-07-bananas-resurrections 1:20:08
[53]: @jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer 1:46:22
[54]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one 0:45:39
[55]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec 0:50:52
[56]: @gist-jai-compile-run-md-7bfa11a287
[57]: @jblow-stream-2019-01-29-christmastream-compiler-programming-1 4:34:41
[58]: @jblow-stream-2021-10-05-compiler-go-brrrrrrrr 3:25:10
[59]: @jblow-stream-2021-11-16-perf 2:28:01
[60]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one 2:36:04
[61]: @jblow-stream-2019-01-29-short-pre-workday-livestream-custom-link 1:16:21
[62]: @jblow-stream-2022-01-01-making-value-people 0:04:26
[63]: @jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer 0:38:41
[64]: @jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer 0:40:04
[65]: @jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead 0:10:10
[66]: @jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead 0:10:03
[67]: @jblow-stream-modern-c 4:36:25
[68]: @jblow-stream-2019-01-29-short-pre-workday-livestream-custom-link 0:35:51
[69]: @valigo-2025-02-27-opengl-loader-library-jai-from-scratch 0:40:10
[70]: @valigo-2025-02-27-opengl-loader-library-jai-from-scratch 0:41:40
[71]: @reddit-2019-07-27-compiler-progress-report-july-2019-ev5dseo
[72]: @jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-1 2:23:09
[73]: @tsoding-daily-2026-04-04-raylib-from-jai 2:10:32
[74]: @tsoding-daily-2026-04-04-raylib-from-jai 0:28:40
[75]: @jblow-stream-2022-07-28-pressing-keys-computer-keyboard 3:21:54
[76]: @jblow-stream-2025-04-19-ball-passing-oepzid4shum 0:12:19
[77]: @valigo-2026-06-16-power-simplicity-jai 0:10:42
[78]: @jblow-stream-2021-11-01-delivering-value-people-also-tea 5:50:08
[79]: @jblow-stream-2021-04-17-do-things-document-ship 1:40:10
[80]: @reddit-2023-09-05-jai-really-not-going-have-package-jz70ynq
[81]: @jblow-stream-2019-01-29-libraries-discussion 1:00:14
[82]: @jblow-stream-2023-03-30-highlight-programming-language-q 0:38:12
[83]: @jblow-stream-2019-01-29-game-engine-programming-miqxnuvbz9i 3:14:51
[84]: @jblow-stream-2021-03-22-making-gains 1:49:51
[85]: @jblow-2020-11-30-making-big-change-without-breaking-program 2:02:55
[86]: @jblow-stream-cutting-down-trees 2:05:46
[87]: @writing-my-first-2026-11-18-learning-jai-programming-episode-1 1:08:05
[88]: @writing-my-first-2026-11-18-learning-jai-programming-episode-1 1:08:38
[89]: @jblow-clips-2026-11-25-jonathan-blow-why-c-javascript-get 0:13:34
[90]: @compiler-options-memory-2026-11-19-learning-jai-programming-episode-2 1:00:20
[91]: @writing-my-first-2026-11-18-learning-jai-programming-episode-1 1:10:40
[92]: @gist-tasks-json-7cb1413b21
