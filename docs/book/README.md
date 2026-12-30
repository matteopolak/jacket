# Learn Jai with Jacket

Most chapters are made of small programs you can edit and run on the page. The ones that need a real machine (files, threads, a native linker) show what they printed when the docs were built. A warning marked Speculative sits under the heading of a feature that few public projects use, so what the page says rests on little code and may change. The [reference pages](../README.md) list everything; the book links to them instead of repeating them.

## Getting started

1. [Installation and a first program](getting-started.md): install Jacket, make a project with `jacket new`, build it and run it.

## The language

2. [Basics](first-look.md): declarations, constants, numbers and casts, loops and printing, in a first calculator that adds and subtracts.
3. [Procedures and multiple results](procedures.md): a parser for precedence and parentheses that returns several results; named and default arguments, `..` arguments, overloads, procedures as values.
4. [Switches, loops and `defer`](control-flow.md): operators as an enum, `if ==` as a switch, `#complete` catching a missed operator, `remove`, and `defer`.
5. [Structs, enums and unions](structs-and-enums.md): tokens and a tree of nodes with `using` and `#as`, unions, flags and distinct types.
6. [Arrays and strings](arrays-and-strings.md): tokens in a resizable array, text as views into the source, error messages built with a `String_Builder`, and a history of results.
7. [The context and allocators](memory.md): the calculator's leak, the implicit context, `#add_context`, allocators and temporary storage.
8. [Polymorphism](polymorphism.md): one lookup for every table, `$T` parameters, polymorphic structs, `#modify`, `$T/Base`, `$$` and `#bake_arguments`.
9. [Files and modules](modules.md): the calculator as a module, `#load`, `#import`, scopes and module parameters.

## Compile-time code

10. [Running code while compiling](compile-time.md): checking the calculator's answers with `#run` and `#assert`, `#if`, and a table written by `#insert`.
11. [Macros and custom iteration](macros.md): error checks as macros, the caller's scope, `Code` and `#code`, and `for_expansion` over a node's operands.
12. [Type info and generated code](type-info.md): `Type` values, `type_info`, notes, `Any`, and a tree printer generated from the node types.
13. [Metaprograms](metaprograms.md): workspaces, compiler messages, a function table built from `@builtin` notes, a check over the calculator's code, and plugins.
14. [Build programs](build-programs.md): a `build.jai` that reads its own arguments, adds constants to the program, applies the build profile and handles the compiler's messages with hooks.

## Working with Jacket

15. [Projects](projects.md): `jacket.toml`, a library and a program that imports it, `jacket fmt`, `jacket lint` and the editor.
16. [Dependencies](dependencies.md): `jacket dep`, versions, the wait before taking a new release, C and C++ libraries, and publishing a library.
17. [Testing](testing.md): `@test` procedures, leak checks, golden files, snapshots and doc tests.
18. [Benchmarking](benchmarking.md): `@bench` procedures, comparing runs and baselines.
19. [Documenting a library](documenting.md): doc comments, examples that run, and a docs site.
20. [Memory safety and the linter](memory-safety.md): what `jacket lint` finds about freed, reset and moved memory.
21. [Build profiles and the output folder](build-profiles.md): `--release`, `[profile.*]`, `target/out` and `jacket clean`.
22. [Build recipes](build-recipes.md): one short `build.jai` for each common job, from a macOS app bundle to running the tests before a build.

## Programs with a window

23. [Windows and drawing](windows.md): a window and its loop, shapes, keys and the mouse, pictures and text, with `Window_Creation`, `Input` and `Simp`.

## Other machines

24. [Other targets](other-targets.md): WebAssembly, 32-bit Linux, boards with no operating system, and the toolchains cross builds use.
