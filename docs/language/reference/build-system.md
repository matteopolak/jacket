# The build system

Build options, targets, cross-compilation, linking, output files and compiler command-line options.

Command-line compilation of a Jai source file does not run a metaprogram by default. [@jblow-2020-12-06-q-programming-language-beta-users, 0:19:03]

## Compiler options

Use `-import_dir` to add module search paths. [@reddit-2023-09-05-jai-really-not-going-have-package-jz70ynq]

Compiler options can be set through the `Compiler` module instead of passing them as command-line arguments. [@gist-jai-compile-run-md-7bfa11a287]

The compiler provides an overload that accepts build options during compilation. [@jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer, 3:19:30]

## Build options and workspaces

A Jai build file can also be written in Jai. [@reddit-2025-05-16-why-dont-jai-users-share-their-msn1uew]

A build can start multiple workspaces for separate targets. [@jblow-2016-03-04-demo-code-modification, 1:09:10]

Workspace build options must be set before the compiler proceeds to writing the executable. [@jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer, 1:46:22]

## Targets and cross-compilation

When compiling for an OS or CPU that differs from the current one, Jai creates a target workspace and a host shadow workspace for that target. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:14:01]

Operations that cannot happen in a target workspace can happen in its host shadow workspace, with results copied to the target workspace. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:14:58]

Each target's host workspace is isolated from other workspaces. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:32:15]

Changing only the CPU target leaves the operating-system target as the current operating system. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 1:25:16]

## Linking

A custom link command can override the compiler's linker arguments and control linking. [@jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer, 0:38:41]

The compiler can build libraries and DLLs, and Jai libraries can be called from C. [@reddit-2019-07-27-compiler-progress-report-july-2019-ev5dseo]

## Working directory

The compiler's working directory is the directory from which it is run. [@jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead, 0:53:08]

Relative paths passed to `add_build_file` depend on the working directory being set to the expected path. [@jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead, 0:52:50]
