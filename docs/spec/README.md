# Specification

The rules of the language, one page per topic. Each rule ends with numbered references to the public video, post or code it comes from; the list at the end of a page names each.

## Indexes

- [Keyword index](index-keywords.md): Every keyword of the language, with `it` and `it_index`, the names a `for` loop declares, and the section that defines each.
- [Directive index](index-directives.md): Every compiler directive, written with a `#`, and the section that defines it.
- [Operator index](index-operators.md): Every operator and the section that defines it.
- [Symbol index](index-symbols.md): Punctuation and other symbols that are not operators, and the section that defines each.

## Basic concepts

- [Lexical structure](basics/lexical.md): The lexical structure covers tokens, statement terminators, identifiers and literals.
- [Variable declarations](basics/declarations.md): A declaration ties a name to a value, and for a variable it also fixes the type and what the variable holds at first.
- [Constants](basics/constants.md): A constant is a name declared with `::`, whose value is known at compile time and cannot change.
- [Scopes and identifiers](basics/scopes.md): A scope is the region of a program in which a name is visible: a block, a file, a module or the global scope.
- [using](basics/using.md): `using` makes the names inside a value, a type or an import usable without naming what holds them.
- [Errors and diagnostics](basics/errors.md): The compiler reports mistakes as errors and warnings, and a program reports its own failures by returning values.

## Types

- [Types](types/types.md): Types are values of the type `Type`, and every constant, variable and expression has one that is fixed during compilation.
- [Pointers](types/pointers.md): A pointer holds the address of a value.
- [Arrays and slices](types/arrays.md): An array holds elements of one type, with a length that is fixed in the type, grows at run time or belongs to a view.
- [Strings](types/strings.md): A `string` is a count of bytes and a pointer to them.
- [Enums](types/enums.md): An enum is a strict integer type with a set of named constant values.
- [Unions and tagged unions](types/unions.md): Union and tagged-union declarations and use.
- [Casts and conversions](types/casts.md): A value changes type through a written cast, an auto cast or, in a few cases, an implicit conversion.
- [Type inference](types/type-inference.md): A declaration or expression without a written type takes one from its value or from its context.
- [Type information and reflection](types/type-info.md): `Type_Info` describes a type to the program, both at compile time and while it runs.

## Structs

- [Structs](structs/structs.md): A struct is a type that groups named members, laid out in memory in the order they are declared.
- [Struct literals and initialization](structs/struct-initialization.md): Literals build struct and array values, and default values fill in what a declaration leaves out.
- [Struct layout and data layout](structs/struct-layout.md): Layout is how a struct's members are placed in memory: their order, alignment, padding and size.
- [Constructors and destructors](structs/constructors.md): Structs have no constructors or destructors, so default values, ordinary procedures and `defer` take their place.

## Expressions and operators

- [Operators and expressions](expressions/operators.md): The operators act on numbers, booleans, pointers and members, and this page also says how they group in an expression.
- [Operator precedence](expressions/precedence.md): Which binary operator takes its operands before which, for each pair that public code shows.
- [Comparison and assignment](expressions/comparison.md): Comparison operators produce booleans, and assignment operators copy a value into a variable.
- [Bitwise operators and shifts](expressions/bit-operators.md): Bitwise operators work on the bits of integers, and shifts and rotations move them.
- [Operator overloading](expressions/operator-overloading.md): A program can declare what an operator does for its own types.

## Statements and control flow

- [Control flow](statements/control-flow.md): `if`, `ifx`, `case`, `while`, `break`, `continue` and `assert`.
- [for loops](statements/for-loops.md): A `for` loop visits the integers of a range, the elements of an array or whatever a type's `for_expansion` macro produces.
- [for_expansion and iterator macros](statements/for-expansion.md): A `for_expansion` is the macro that a `for` loop runs to iterate over a value of a type.
- [defer](statements/defer.md): The `defer` statement and when deferred code runs.

## Procedures

- [Procedures](procedures/procedures.md): A procedure is what most other languages call a function: a value that takes arguments, runs a body and can return results.
- [Procedure declarations and bodies](procedures/procedure-declarations.md): A procedure declaration is a name, `::`, a signature and a body.
- [Procedure types and values](procedures/procedure-types.md): A procedure type is written as a signature, and a value of it refers to a procedure.
- [Parameters and arguments](procedures/arguments.md): A procedure declares parameters, and each call supplies arguments for them by position, by name or from their defaults.
- [Return values](procedures/returns.md): A procedure can return one value or several, which may be named and may be marked as required.
- [Lambdas and nested procedures](procedures/lambdas.md): Anonymous procedures, quick lambdas, nested and local procedures and captures.
- [Inlining](procedures/inlining.md): `inline` procedures and calls.
- [Procedure overloading](procedures/overloading.md): Procedures can share a name, and each call picks the one whose parameters match its arguments.
- [The program entry point](procedures/entry-point.md): `main` and how the compiler picks the entry point.

## Context and memory

- [The context](memory/context.md): The `context` is a structure that every procedure receives implicitly, and it carries the allocator, the logger and temporary storage.
- [Allocators and temporary storage](memory/allocators.md): An allocator is a procedure that hands out memory, and temporary storage is a region for data with brief lifetimes.

## Polymorphism

- [Polymorphic procedures](polymorphism/polymorphism.md): A polymorphic procedure leaves some of its types or compile-time values open, and each call fills them in.
- [Polymorphic types and variables](polymorphism/polymorphic-types.md): A polymorph variable, written with `$`, stands for a type or value that each use of a struct or procedure fills in.
- [Polymorphic parameters](polymorphism/polymorphic-parameters.md): A `$` on a parameter or its type makes a procedure compile a version for the values or types each call gives it.
- [Polymorphic structs](polymorphism/polymorphic-structs.md): A struct can take parameters, and each set of arguments yields its own struct type.
- [How polymorphic calls are matched](polymorphism/polymorph-solving.md): The compiler matches each call against the declared parameters, makes an instance for the types it solves, and reuses that instance where it can.
- [#modify](polymorphism/modify.md): The `#modify` directive on procedures and structs.
- [Baking arguments](polymorphism/baking.md): `#bake_arguments`, `#bake_constants` and baked constants.

## Macros and code

- [Macros](macros/macros.md): A macro is a procedure marked `#expand`, whose body is expanded where it is called.
- [Macro expansion and scope](macros/macro-scope.md): A macro's names are its own: this page says where they resolve and what the macro can see or export.
- [Scope values and #scope_* directives](macros/scope-values.md): A `Scope` is a value that stands for a code scope, so that a macro can look names up in it or insert code into it.
- [Backticks](macros/backticks.md): The backtick in macros, which names or acts in the caller's scope.
- [Code values and #code](macros/code-values.md): A `Code` value holds a piece of program as a syntax tree, which compile-time code can pass around and insert.
- [Syntax trees and code nodes](macros/syntax-trees.md): The `Code_*` node types, getting nodes and modifying syntax trees.

## Compile-time execution and metaprogramming

- [Compile-time execution](compile-time/compile-time-execution.md): Compile-time execution runs Jai code while the compiler is building the program.
- [Alignment, assertion and declaration directives, and notes](compile-time/directives.md): Directives that no topic page covers, and `@` notes.
- [#run](compile-time/directives-run.md): `#run` is the directive that runs code at compile time.
- [#insert](compile-time/directives-insert.md): `#insert` places code into the program at the point where it appears, and that code is often text written as a here string.
- [Static if](compile-time/static-if.md): Compile-time `#if`.
- [The metaprogram](compile-time/metaprogram.md): A metaprogram is a Jai program that specifies how the rest of a program is built.
- [The compiler message loop](compile-time/messages.md): A metaprogram follows and changes a build by reading the messages the compiler sends it.
- [Workspaces](compile-time/workspaces.md): A workspace is an isolated environment in which the compiler builds one program.

## Modules and building

- [Imports, loads and file scopes](modules/imports.md): `#import` brings a module into a program, `#load` brings in a source file, and three scopes decide which declarations each file can see.
- [The build system](modules/build-system.md): A Jai program is built by Jai code that runs at compile time and sets the options, files and link step of the build.
- [Targets and platforms](modules/targets.md): A target is the operating system and processor a program is compiled for, which can differ from the machine that compiles it.

## Foreign code and low-level

- [Foreign procedures and C calls](foreign/foreign.md): A `#foreign` procedure is implemented in a library outside the program, and a `#c_call` procedure uses the C calling convention.
- [Intrinsics, atomics and assembly](foreign/intrinsics.md): An intrinsic is a procedure whose code the compiler supplies, and `#asm` blocks hold processor instructions written inline.

## Extensions

- [Intrinsics and assembly extensions](extensions/intrinsics-extensions.md): Inline `#asm` for arm64, and how `jaic` runs an assembly block.
- [Struct layout extensions](extensions/struct-layout-extensions.md): `#align` on a whole struct or union.
- [Target extensions](extensions/targets-extensions.md): Targets named by LLVM triple, and 32-bit WebAssembly.
- [Build system extensions](extensions/build-system-extensions.md): How `jaic` picks a code generator, and its command-line options.
- [Metaprogram extensions](extensions/metaprogram-extensions.md): How `jaic` starts a build, runs plugins, orders its messages, fills syntax nodes, reads quotes in notes, treats unknown `#compiler` procedures and debugs compile-time code.
- [Error and warning extensions](extensions/errors-extensions.md): The errors and warnings `jaic` adds to those of the language.
- [Float constant extensions](extensions/float-constant-extensions.md): The type `jaic` gives an untyped float constant that nothing else types.
- [Distinct type extensions](extensions/distinct-type-extensions.md): `#from`, which lets a distinct integer type take other integers as its own bits.
