# Learn Jai with Jacket

This book teaches the Jai language and the Jacket toolchain together, from installing them to writing programs that build other programs. Read it in order: each chapter uses only what the chapters before it showed.

Most chapters are made of small programs you can edit and run on the page. The ones that need a real machine (files, threads, a native linker) show what they printed when the docs were built. The [reference pages](../README.md) list everything; the book links to them instead of repeating them.

## Getting started

1. Installation and a first program (`getting-started.md`): install Jacket, make a project with `jacket new`, build it and run it.

## The language

2. Values and types (`values-and-types.md`): variables, constants, numbers, booleans, casts and `print`.
3. Control flow (`control-flow.md`): `if`, `for` over ranges, `while`, `break` and `continue`, `if ==` as a switch, and `defer`.
4. Procedures (`procedures.md`): parameters, several results, default and named arguments, overloads and local procedures.
5. Structs, enums and unions (`structs-and-enums.md`): grouping data, initial values, `using`, enums and enum flags.
6. Arrays and strings (`arrays-and-strings.md`): fixed arrays, array views, resizable arrays, strings and building text.
7. Memory and allocators (`memory.md`): pointers, `New` and `free`, the context, allocators and temporary storage.
8. Polymorphism (`polymorphism.md`): procedures and structs that take types as parameters.
9. Files and modules (`modules.md`): `#load`, `#import`, writing a module and module parameters.

## Working with Jacket

10. Projects (`projects.md`): `jacket.toml`, the entry file and import path, `jacket fmt`, `jacket lint` and the editor.
11. Dependencies (`dependencies.md`): `jacket dep add`, `update` and `sync`, versions, release age, and shared copies.
12. Testing (`testing.md`): `@test` procedures, checks, golden files, snapshots and doc tests.
13. Benchmarking (`benchmarking.md`): `@bench` procedures, comparing runs and baselines.
14. Documenting a library (`documenting.md`): doc comments, examples that run, and a docs site.
15. Memory safety and the linter (`memory-safety.md`): what `jacket lint` finds about freed, reset and moved memory.
16. Build profiles and the output folder (`build-profiles.md`): `--release`, `[profile.*]`, `target/out` and `jacket clean`.

## Compile-time code

17. Running code while compiling (`compile-time.md`): `#run`, `#insert`, `#code`, and reading types with type info.
18. Metaprograms (`metaprograms.md`): workspaces, build options, compiler messages and plugins.
19. Build programs (`build-programs.md`): a `build.jai` that sets its own options, one that builds other workspaces, and the `Extensions/Build_Profile` helpers.

## Other machines

20. Other targets (`other-targets.md`): WebAssembly, boards, other Linux CPUs, and the toolchains cross builds use.
