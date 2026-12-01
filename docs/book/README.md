# Learn Jai with Jacket

This book teaches the Jai language and the Jacket toolchain to programmers who already know C, C++, Rust, Zig or a similar language. It spends little time on what every language has and most of it on what Jai does differently: several results without tuples, switches that cannot fall through by accident, the implicit context, macros that reach into their caller, and ordinary Jai code that runs while compiling.

Most chapters are made of small programs you can edit and run on the page. The ones that need a real machine (files, threads, a native linker) show what they printed when the docs were built. The [reference pages](../README.md) list everything; the book links to them instead of repeating them.

## Getting started

1. [Installation and a first program](getting-started.md): install Jacket, make a project with `jacket new`, build it and run it.

## The language

2. [Jai for C and Rust programmers](tour.md): declarations, constants, numbers and casts, loops, printing, and what Jai leaves out.
3. [Procedures and multiple results](procedures.md): several results, named and default arguments, `..` arguments, overloads, no closures, procedures as values.
4. [Switches, loops and defer](control-flow.md): `if ==` as a switch, `#through`, `#complete`, `remove` and pointer iteration, and `defer`.
5. [Structs, enums and unions](structs-and-enums.md): literals, `using` and `#as`, enums and flags, unions, `#overlay` and distinct types.
6. [Arrays and strings](arrays-and-strings.md): fixed arrays, array views, resizable arrays, strings and building text.
7. [The context and allocators](memory.md): pointers, `New` and `free`, the implicit context, `#add_context`, allocators and temporary storage.
8. [Polymorphism](polymorphism.md): `$T` parameters, polymorphic structs, `#modify`, `$T/Base`, `$$` and `#bake_arguments`.
9. [Files and modules](modules.md): `#load`, `#import`, writing a module, scopes and module parameters.

## Compile-time code

10. [Running code while compiling](compile-time.md): `#run`, `#assert`, `#if` and `#insert`.
11. [Macros and custom iteration](macros.md): `#expand`, backtick names, `Code` and `#code`, and `for_expansion`.
12. [Type info and generated code](type-info.md): `Type` values, `type_info`, notes, `Any`, and generating a structure of arrays.
13. [Metaprograms](metaprograms.md): workspaces, build options, compiler messages and plugins.
14. [Build programs](build-programs.md): a `build.jai` that reads its own arguments, adds constants to the program and decides where the executable goes.

## Working with Jacket

15. [Projects](projects.md): `jacket.toml`, the entry file and import path, `jacket fmt`, `jacket lint` and the editor.
16. [Dependencies](dependencies.md): `jacket dep add`, `update` and `sync`, versions, release age, and shared copies.
17. [Testing](testing.md): `@test` procedures, checks, golden files, snapshots and doc tests.
18. [Benchmarking](benchmarking.md): `@bench` procedures, comparing runs and baselines.
19. [Documenting a library](documenting.md): doc comments, examples that run, and a docs site.
20. [Memory safety and the linter](memory-safety.md): what `jacket lint` finds about freed, reset and moved memory.
21. [Build profiles and the output folder](build-profiles.md): `--release`, `[profile.*]`, `target/out` and `jacket clean`.

## Other machines

22. [Other targets](other-targets.md): WebAssembly, boards, other Linux CPUs, and the toolchains cross builds use.
