# Language reference

What the Jai language and its compiler do, one page per topic. Every paragraph ends with the public sources it comes from. A citation is a key in square brackets after an at sign, with the time in the video after a comma; the key names a video, post or repository in the [source catalogue](../../sources/README.md).

## Sections

- [Lexical structure](lexical.md): Tokens, literals, comments, identifiers, keywords and statement terminators. 21 rules.
- [Variable declarations](declarations.md): Variable declarations, compound declarations, order and globals. 52 rules.
- [Constants](constants.md): Constant declarations, compile-time constants and `#is_constant`. 27 rules.
- [Initialization](initialization.md): Default initialization, initializers, `---` and zero values. 20 rules.
- [Scopes and identifiers](scopes.md): Scopes, file and global scope, identifier lookup, shadowing and export. 47 rules.
- [Scope export and visibility](scope-export.md): Exporting declarations from a scope and what is visible where. 7 rules.
- [Types](types.md): Built-in and user-defined types: integers, floats, bool, `any`, optional, aliases and `size_of`. 71 rules.
- [Pointers](pointers.md): Pointers, dereferencing, relative pointers and null. 47 rules.
- [Arrays and slices](arrays.md): Fixed, resizable and dynamic arrays, slices, bucket arrays and bounds checking. 63 rules.
- [Strings](strings.md): The `string` type: data, comparison and conversion. 29 rules.
- [Casts and conversions](casts.md): Explicit casts, `xx`, implicit conversions and numeric conversions. 35 rules.
- [Type inference](type-inference.md): How the compiler infers the type of a declaration or expression. 16 rules.
- [Type information and reflection](type-info.md): `Type_Info`, `type_of`, runtime type information and reflection. 67 rules.
- [Operators and expressions](operators.md): Operators, precedence and the conditional expression `ifx`. 60 rules.
- [Comparison and assignment](comparison.md): Comparison, equality and assignment operators. 29 rules.
- [Bitwise operators and shifts](bit-operators.md): Bitwise operators, shifts and swizzling. 14 rules.
- [Operator overloading](operator-overloading.md): Defining operators for your own types. 20 rules.
- [Structs](structs.md): Struct declarations, members, nesting, pointers to structs and comparison. 51 rules.
- [Struct members and access](struct-members.md): Members, fields, member access and dereferencing struct pointers. 28 rules.
- [Struct literals and initialization](struct-initialization.md): Struct and array literals, initializers and default values. 58 rules.
- [Struct layout and data layout](struct-layout.md): Alignment, padding, packing, size, placement, SOA and bitfields. 16 rules.
- [Enums](enums.md): Enum declarations, values, flags and `is_set`. 62 rules.
- [Unions and tagged unions](unions.md): Union and tagged-union declarations and use. 21 rules.
- [Constructors and destructors](constructors.md): Struct constructors and destructors and when they run. 3 rules.
- [Procedures](procedures.md): Procedure declarations, types, calls, inlining and notes. 38 rules.
- [Procedure calls](procedure-calls.md): Calling procedures: call syntax, resolution and evaluation. 27 rules.
- [Procedure declarations and bodies](procedure-declarations.md): Declaring procedures: headers, bodies, signatures and notes. 38 rules.
- [Compile-time procedures](compile-time-procedures.md): Procedures that run at compile time and compiler-provided procedures. 8 rules.
- [Procedure types and values](procedure-types.md): Procedure types, pointers and values. 19 rules.
- [The program entry point](entry-point.md): `main` and how the compiler picks the entry point. 9 rules.
- [Inlining](inlining.md): `inline` procedures and calls. 12 rules.
- [Variadic arguments](varargs.md): Variadic parameters, spreading arrays into arguments and `..`. 15 rules.
- [Default, named and optional arguments](default-arguments.md): Default values, named arguments and optional arguments. 26 rules.
- [Parameters and arguments](arguments.md): Parameters, default and named arguments, varargs and how arguments are passed. 71 rules.
- [Return values](returns.md): Return values, multiple returns, named returns and `#must`. 53 rules.
- [Lambdas and nested procedures](lambdas.md): Anonymous procedures, quick lambdas, nested and local procedures and captures. 31 rules.
- [Foreign procedures and C calls](foreign.md): `#foreign` procedures, `#c_call` and calling conventions. 29 rules.
- [Polymorphic types and variables](polymorphic-types.md): Polymorphic type parameters, `$` variables, autopoly and size polymorphism. 28 rules.
- [Polymorphic parameters](polymorphic-parameters.md): `$` parameters, polymorphic arguments and return types of polymorphic procedures. 36 rules.
- [Polymorphic functions](polymorphic-functions.md): Declaring and calling polymorphic functions and routines. 26 rules.
- [Polymorphic procedures](polymorphism.md): Polymorphic procedures: `$` parameters, polymorphic types and values, return types. 66 rules.
- [Polymorphic structs](polymorphic-structs.md): Structs with `$` parameters and how they are instantiated. 36 rules.
- [How polymorphic calls are matched](polymorph-solving.md): How a polymorphic call is matched, instantiated, shared and reused. 44 rules.
- [#modify](modify.md): The `#modify` directive on procedures and structs. 25 rules.
- [Baking arguments](baking.md): `#bake_arguments`, `#bake_values` and baked constants. 30 rules.
- [Procedure overloading](overloading.md): Overloaded procedures, overload sets and how a call picks one. 60 rules.
- [Macros](macros.md): Macros and `#expand`: declarations, parameters, arguments and return. 59 rules.
- [Macro declarations, parameters and calls](macro-calls.md): Declaring a macro, its parameters and arguments, calls and return. 16 rules.
- [Macro expansion and scope](macro-scope.md): How a macro call is expanded, where its names resolve and what it can see or export. 42 rules.
- [Scope values and #scope_* directives](scope-values.md): The `Scope` type, `#scope_caller`, `#scope_bind`, `#scope_make`, `#insert,scope` and member lookup on a scope value. 13 rules.
- [Backticks](backticks.md): The backtick in macros, which names or acts in the caller's scope. 19 rules.
- [Code values and #code](code-values.md): `#code` values, code parameters, `code_of` and inserting code into a macro. 39 rules.
- [or_else and or_return](or-operators.md): The `or_else` and `or_return` macros for handling failure values. 16 rules.
- [Control flow](control-flow.md): `if`, `ifx`, `switch`, `while`, `goto`, `break`, `continue` and `assert`. 53 rules.
- [for loops and for_expansion](for-loops.md): The `for` statement over ranges, arrays and custom iterators, and the `for_expansion` macros that define how a type is iterated. 34 rules.
- [for_expansion and iterator macros](for-expansion.md): `for_expansion` macros, iterator names and loop controls. 43 rules.
- [defer](defer.md): The `defer` statement and when deferred code runs. 33 rules.
- [using](using.md): The `using` keyword on declarations, parameters, struct members and imports. 49 rules.
- [Errors and diagnostics](errors.md): What the compiler reports as an error, how programs report errors, and the error-return idiom. 71 rules.
- [The context](context.md): The implicit `context`, `push_context` and `#add_context`. 67 rules.
- [Allocators and temporary storage](allocators.md): Allocators, `new`, `alloc`, heap and temporary storage. 46 rules.
- [Directives and notes](directives.md): Other `#` directives and `@` notes. 46 rules.
- [#run](directives-run.md): The `#run` directive and `#run_and_insert`. 69 rules.
- [#insert and body text](directives-insert.md): `#insert`, `#body_text` and here strings. 42 rules.
- [Static if](static-if.md): Compile-time `#if`. 26 rules.
- [Imports, loads and file scopes](imports.md): `#import`, `#load`, module lookup and the file, module and export scopes. 71 rules.
- [Compile-time execution](compile-time-execution.md): Running code at compile time: what can run, what it can touch and what it returns. 47 rules.
- [The metaprogram](metaprogram.md): Metaprograms, plugins, the `Compiler` module interface and test runners. 56 rules.
- [Compilation model and the default metaprogram](compilation-model.md): Compilation order, units, phases and the default metaprogram. 31 rules.
- [The Compiler module interface](compiler-interface.md): Procedures and types of the `Compiler` module available to a metaprogram. 5 rules.
- [Plugins and test runners](plugins.md): Metaprogram plugins and test runners. 12 rules.
- [The compiler message loop](messages.md): `compiler_wait_for_message`, message kinds and intercepting a build. 36 rules.
- [Workspaces](workspaces.md): Creating, configuring and compiling workspaces. 54 rules.
- [Syntax trees and code nodes](syntax-trees.md): The `Code_*` node types, getting nodes and modifying syntax trees. 18 rules.
- [Intrinsics, atomics and assembly](intrinsics.md): Compiler intrinsics, atomic operations, SIMD and inline `#asm`. 52 rules.
- [Linking and libraries](linking.md): Linking, static and dynamic libraries and the C runtime. 17 rules.
- [The build system](build-system.md): Build options, targets, cross-compilation, linking, output files and compiler command-line options. 71 rules.
- [Targets and platforms](targets.md): Targets, cross-compilation and platform selection. 18 rules.

## How it is written

The rules are written from claims extracted from public videos, posts and code. Each claim has a source and a place in it; a rule cites the claims it states, up to three. The pages are regenerated as claims arrive; a page is rewritten only when its claims change.

- When sources disagree, the newest dated source wins and only the current behaviour is stated.
- Rules from high-confidence claims are preferred. A medium-confidence claim is used only when nothing better covers the point, and a low-confidence claim is never used alone.
- A claim that states no checkable behaviour is left out, and so is anything the claims do not support.
- Module APIs are not described here; they are cited in the standard library's doc comments.

To regenerate: `PYTHONPATH=tools python3 tools/spec/write_spec.py`. See [sources](../../sources/README.md).
