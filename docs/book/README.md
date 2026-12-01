# Learn Jai with Jacket

This book teaches the Jai language and the Jacket toolchain to people who already program. It spends little time on what every language has and most of it on what Jai does differently: several results without tuples, switches that cannot fall through by accident, the implicit context, macros that reach into their caller, and ordinary Jai code that runs while compiling.

The language chapters build one program, `calc`, an evaluator for expressions such as `2 * max(width, 3)`. Each chapter starts from a problem the previous version of calc has, and fixes it with the feature the chapter teaches.

Most chapters are made of small programs you can edit and run on the page. The ones that need a real machine (files, threads, a native linker) show what they printed when the docs were built. The [reference pages](../README.md) list everything; the book links to them instead of repeating them.

## Getting started

1. [Installation and a first program](getting-started.md): install Jacket, make a project with `jacket new`, build it and run it.

## The language

2. [A first look at Jai](first-look.md): declarations, constants, numbers and casts, loops and printing, in a first calc that adds and subtracts.
3. [Procedures and multiple results](procedures.md): a tokenizer that returns several results; named and default arguments, `..` arguments, overloads, procedures as values.
4. [Switches, loops and defer](control-flow.md): token kinds as an enum, `if ==` as a switch, `#complete` catching a missed operator, `remove`, and `defer`.
5. [Structs, enums and unions](structs-and-enums.md): tokens and a tree of nodes with `using` and `#as`, unions, flags and distinct types.
6. [Arrays and strings](arrays-and-strings.md): tokens in a resizable array, text as views into the source, and error messages built with a `String_Builder`.
7. [The context and allocators](memory.md): calc's leak, the implicit context, `#add_context`, allocators and temporary storage.
8. [Polymorphism](polymorphism.md): one lookup for every table, `$T` parameters, polymorphic structs, `#modify`, `$T/Base`, `$$` and `#bake_arguments`.
9. [Files and modules](modules.md): calc as a module, `#load`, `#import`, scopes and module parameters.

## Compile-time code

10. [Running code while compiling](compile-time.md): checking calc's answers with `#run` and `#assert`, `#if`, and a table written by `#insert`.
11. [Macros and custom iteration](macros.md): error checks as macros, backtick names, `Code` and `#code`, and `for_expansion` over a node's children.
12. [Type info and generated code](type-info.md): `Type` values, `type_info`, notes, `Any`, and a tree printer generated from the node types.
13. [Metaprograms](metaprograms.md): workspaces, compiler messages, a function table built from `@builtin` notes, a check over calc's code, and plugins.
14. [Build programs](build-programs.md): calc's `build.jai` reads its own arguments, adds constants to the program, applies the build profile and decides where the executable goes.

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
