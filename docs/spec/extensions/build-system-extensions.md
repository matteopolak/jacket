# Build system extensions

How `jaic` picks a code generator, and its command-line options.

Extends [The build system](../modules/build-system.md).

## Code generators

`Build_Options.backend` chooses the code generator: `.LLVM`, or `.X64` for `jaic`'s own, `direct`, which also writes arm64 and WebAssembly. LLVM writes a program `direct` cannot. `llvm_options` configure LLVM, so an `.X64` program is built without the optimizations they ask for.

`.DEFAULT`, the value of a program that names neither, gives an optimized program to LLVM and any other to `direct`. `-backend direct` and `-backend llvm` replace what the program says for the whole build.

## Command-line options

`jaic -help` lists the options. The [command-line reference](../../reference/tools.md) describes each.

## Project import paths

The folders in a project's `import-path` are searched after the `modules` folder next to the main file and before the `-import_dir` folders.
