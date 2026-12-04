# The build system

Build options, targets, cross-compilation, linking, output files and compiler command-line options.

Command-line compilation of a Jai source file does not run a metaprogram by default. [@jblow-talks-4, 0:19:03]

## Compiler options

Use `-import_dir` to add module search paths. [@reddit-43]

Compiler options can be set through the `Compiler` module instead of passing them as command-line arguments. [@gist-2]

The compiler provides an overload that accepts build options during compilation. [@stream-archives-44, 3:19:30]

## Build options and workspaces

A Jai build file can also be written in Jai. [@reddit-65]

A build can start multiple workspaces for separate targets. [@jblow-talks-1, 1:09:10]

Workspace build options must be set before the compiler proceeds to writing the executable. [@stream-archives-44, 1:46:22]

## Targets and cross-compilation

When compiling for an OS or CPU that differs from the current one, Jai creates a target workspace and a host shadow workspace for that target. [@community-videos-15, 4:14:01]

Operations that cannot happen in a target workspace can happen in its host shadow workspace, with results copied to the target workspace. [@community-videos-15, 4:14:58]

Each target's host workspace is isolated from other workspaces. [@community-videos-15, 4:32:15]

Changing only the CPU target leaves the operating-system target as the current operating system. [@community-videos-15, 1:25:16]

## Linking

A custom link command can override the compiler's linker arguments and control linking. [@stream-archives-44, 0:38:41]

The compiler can build libraries and DLLs, and Jai libraries can be called from C. [@reddit-4]

## Working directory

The compiler's working directory is the directory from which it is run. [@stream-archives-7, 0:53:08]

Relative paths passed to `add_build_file` depend on the working directory being set to the expected path. [@stream-archives-7, 0:52:50]
