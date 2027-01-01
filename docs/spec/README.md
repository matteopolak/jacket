# Specification

The rules of the language, one page per topic. Each rule ends with numbered references to the public video, post or code it comes from; the list at the end of a page names each.

## Indexes

- [Keyword index](index-keywords.md): Every keyword of the language, with `it` and `it_index`, the names a `for` loop declares, and the section that defines each.
- [Directive index](index-directives.md): Every compiler directive, written with a `#`, and the section that defines it.
- [Operator index](index-operators.md): Every operator and the section that defines it.
- [Symbol index](index-symbols.md): Punctuation and other symbols that are not operators, and the section that defines each.

## Basic concepts

- [Lexical structure](basics/lexical.md): Tokens, statement terminators, identifiers and literals.
- [Variable declarations](basics/declarations.md): Variable declarations, compound declarations, order and globals.
- [Constants](basics/constants.md): Constant declarations, compile-time constants and `is_constant`.
- [Initialization](basics/initialization.md): Default initialization, initializers, `---` and zero values.
- [Scopes and identifiers](basics/scopes.md): Scopes, file and global scope, identifier lookup, shadowing and export.
- [Scope export and visibility](basics/scope-export.md): Exporting declarations from a scope and what is visible where.
- [using](basics/using.md): The `using` keyword on declarations, parameters, struct members and imports.
- [Errors and diagnostics](basics/errors.md): What the compiler reports as an error, how programs report errors, and the error-return idiom.

## Types

- [Types](types/types.md): Built-in and user-defined types: integers, floats, bool, `Any`, aliases and `size_of`.
- [Pointers](types/pointers.md): Pointers, dereferencing, relative pointers and null.
- [Arrays and slices](types/arrays.md): Fixed, resizable and dynamic arrays, slices, bucket arrays and bounds checking.
- [Strings](types/strings.md): The `string` type: data, comparison and conversion.
- [Enums](types/enums.md): Enum declarations, values and flags.
- [Unions and tagged unions](types/unions.md): Union and tagged-union declarations and use.
- [Casts and conversions](types/casts.md): Explicit casts, `xx`, implicit conversions and numeric conversions.
- [Type inference](types/type-inference.md): How the compiler infers the type of a declaration or expression.
- [Type information and reflection](types/type-info.md): `Type_Info`, `type_of`, runtime type information and reflection.

## Structs

- [Structs](structs/structs.md): Struct declarations, members, nesting, pointers to structs and comparison.
- [Struct members and access](structs/struct-members.md): Members, fields, member access and dereferencing struct pointers.
- [Struct literals and initialization](structs/struct-initialization.md): Struct and array literals, initializers and default values.
- [Struct layout and data layout](structs/struct-layout.md): Alignment, padding, packing, size, placement, SOA and bitfields.
- [Constructors and destructors](structs/constructors.md): Structs have no constructors or destructors, and this is what takes their place.

## Expressions and operators

- [Operators and expressions](expressions/operators.md): Operators, precedence, addresses, member access and casts.
- [Operator precedence](expressions/precedence.md): Which binary operator takes its operands before which, for each pair that public code shows.
- [Comparison and assignment](expressions/comparison.md): Comparison, equality and assignment operators.
- [Bitwise operators and shifts](expressions/bit-operators.md): Bitwise operators, shifts and swizzling.
- [Operator overloading](expressions/operator-overloading.md): Defining operators for your own types.

## Statements and control flow

- [Control flow](statements/control-flow.md): `if`, `ifx`, `case`, `while`, `break`, `continue` and `assert`.
- [for loops](statements/for-loops.md): The `for` statement over ranges, arrays and custom iterators.
- [for_expansion and iterator macros](statements/for-expansion.md): `for_expansion` macros, iterator names and loop controls.
- [defer](statements/defer.md): The `defer` statement and when deferred code runs.

## Procedures

- [Procedures](procedures/procedures.md): Procedure declarations, types, calls, inlining and notes.
- [Procedure declarations and bodies](procedures/procedure-declarations.md): Declaring procedures: headers, bodies, signatures and notes.
- [Procedure calls](procedures/procedure-calls.md): Calling procedures: call syntax, resolution and evaluation.
- [Procedure types and values](procedures/procedure-types.md): Procedure types, pointers and values.
- [Parameters and arguments](procedures/arguments.md): Parameters, default and named arguments, varargs and how arguments are passed.
- [Default, named and optional arguments](procedures/default-arguments.md): Default values, named arguments and optional arguments.
- [Variadic arguments](procedures/varargs.md): Variadic parameters, spreading arrays into arguments and `..`.
- [Return values](procedures/returns.md): Return values, multiple returns, named returns and `#must`.
- [Lambdas and nested procedures](procedures/lambdas.md): Anonymous procedures, quick lambdas, nested and local procedures and captures.
- [Inlining](procedures/inlining.md): `inline` procedures and calls.
- [Procedure overloading](procedures/overloading.md): Overloaded procedures, overload sets and how a call picks one.
- [The program entry point](procedures/entry-point.md): `main` and how the compiler picks the entry point.

## Context and memory

- [The context](memory/context.md): The implicit `context`, `push_context` and `#add_context`.
- [Allocators and temporary storage](memory/allocators.md): Allocators, `New`, `alloc`, heap and temporary storage.

## Polymorphism

- [Polymorphic procedures](polymorphism/polymorphism.md): Polymorphic procedures: `$` parameters, polymorphic types and values, return types.
- [Polymorphic types and variables](polymorphism/polymorphic-types.md): Polymorphic type parameters, `$` variables, autopoly and size polymorphism.
- [Polymorphic parameters](polymorphism/polymorphic-parameters.md): `$` parameters, polymorphic arguments and return types of polymorphic procedures.
- [Polymorphic functions](polymorphism/polymorphic-functions.md): Declaring and calling polymorphic functions and routines.
- [Polymorphic structs](polymorphism/polymorphic-structs.md): Structs with `$` parameters and how they are instantiated.
- [How polymorphic calls are matched](polymorphism/polymorph-solving.md): How a polymorphic call is matched, instantiated, shared and reused.
- [#modify](polymorphism/modify.md): The `#modify` directive on procedures and structs.
- [Baking arguments](polymorphism/baking.md): `#bake_arguments`, `#bake_constants` and baked constants.

## Macros and code

- [Macros](macros/macros.md): Macros and `#expand`: declarations, parameters, arguments and return.
- [Macro declarations, parameters and calls](macros/macro-calls.md): Declaring a macro, its parameters and arguments, calls and return.
- [Macro expansion and scope](macros/macro-scope.md): How a macro call is expanded, where its names resolve and what it can see or export.
- [Scope values and #scope_* directives](macros/scope-values.md): The `Scope` type, `#scope_caller`, `#scope_bind`, `#scope_make`, `#insert,scope` and member lookup on a scope value.
- [Backticks](macros/backticks.md): The backtick in macros, which names or acts in the caller's scope.
- [Code values and #code](macros/code-values.md): `#code` values, code parameters, `code_of` and inserting code into a macro.
- [Syntax trees and code nodes](macros/syntax-trees.md): The `Code_*` node types, getting nodes and modifying syntax trees.

## Compile-time execution and metaprogramming

- [Compile-time execution](compile-time/compile-time-execution.md): Running code at compile time: what can run, what it can touch and what it returns.
- [Compile-time procedures](compile-time/compile-time-procedures.md): Procedures that run at compile time and compiler-provided procedures.
- [Directives and notes](compile-time/directives.md): Other `#` directives and `@` notes.
- [#run](compile-time/directives-run.md): The `#run` directive.
- [#insert](compile-time/directives-insert.md): `#insert` and here strings.
- [Static if](compile-time/static-if.md): Compile-time `#if`.
- [The metaprogram](compile-time/metaprogram.md): What a metaprogram is, when it runs, what it receives from the compiler and what it can do to the build.
- [Compilation model and the default metaprogram](compile-time/compilation-model.md): Compilation order, units, phases and the default metaprogram.
- [The Compiler module interface](compile-time/compiler-interface.md): Procedures and types of the `Compiler` module available to a metaprogram.
- [Plugins and test runners](compile-time/plugins.md): Metaprogram plugins and test runners.
- [The compiler message loop](compile-time/messages.md): `compiler_wait_for_message`, message kinds, message order and intercepting a build.
- [Workspaces](compile-time/workspaces.md): Creating, configuring and compiling workspaces.

## Modules and building

- [Imports, loads and file scopes](modules/imports.md): `#import`, `#load`, module lookup and the file, module and export scopes.
- [The build system](modules/build-system.md): Build options, targets, cross-compilation, linking, output files and compiler command-line options.
- [Targets and platforms](modules/targets.md): Targets, cross-compilation and platform selection.
- [Linking and libraries](modules/linking.md): Linking, static and dynamic libraries and the C runtime.

## Foreign code and low-level

- [Foreign procedures and C calls](foreign/foreign.md): `#foreign` procedures, `#c_call` and calling conventions.
- [Intrinsics, atomics and assembly](foreign/intrinsics.md): Compiler intrinsics, atomic operations, SIMD and inline `#asm`.

## Extensions

- [Intrinsics and assembly extensions](extensions/intrinsics-extensions.md): Inline `#asm` for arm64, and how `jaic` runs an assembly block.
- [Struct layout extensions](extensions/struct-layout-extensions.md): `#align` on a whole struct or union.
- [Target extensions](extensions/targets-extensions.md): Targets named by LLVM triple, and 32-bit WebAssembly.
- [Build system extensions](extensions/build-system-extensions.md): How `jaic` picks a code generator, and its command-line options.
- [Metaprogram extensions](extensions/metaprogram-extensions.md): How `jaic` starts a build, runs plugins, orders its messages, fills syntax nodes, reads quotes in notes, treats unknown `#compiler` procedures and debugs compile-time code.
- [Error and warning extensions](extensions/errors-extensions.md): The errors and warnings `jaic` adds to those of the language.
