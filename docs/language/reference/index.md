# Language reference

What the Jai language and its compiler do, one page per topic. Every rule ends with the public sources it comes from, as `[@key, h:mm:ss]`: the key names a video, post or repository in the [source catalogue](../../sources/README.md), and the time is the place in the video.

## Sections

- [Lexical structure](lexical.md): Tokens, literals, comments, identifiers, keywords and statement terminators. 1 rule.
- [Declarations and constants](declarations.md): Variable and constant declarations, type inference, initialization, scope and identifiers. 13 rules.
- [Types](types.md): Built-in and user-defined types, arrays, pointers, casts and conversions. 17 rules.
- [Operators and expressions](operators.md): Operators, operator overloading and the conditional expression `ifx`. 11 rules.
- [Structs, enums and unions](structs.md): Struct, enum and union declarations, literals, member access, initialization, flags and bitfields. 23 rules.
- [Procedures](procedures.md): Procedure declarations, parameters, return values, calls and procedure notes. 38 rules.
- [Polymorphism](polymorphism.md): Polymorphic procedures and structs, `$` parameters, `#modify`, baking arguments and overloads. 28 rules.
- [Macros and code values](macros.md): Macros, `#expand`, `#code` values, backticks and code insertion. 13 rules.
- [Control flow](control-flow.md): `if`, `ifx`, `switch`, `while`, `goto`, `break`, `continue` and `assert`. 13 rules.
- [for loops and for_expansion](for-loops.md): The `for` statement over ranges, arrays and custom iterators, and the `for_expansion` macros that define how a type is iterated. 11 rules.
- [defer](defer.md): The `defer` statement and when deferred code runs. 6 rules.
- [using](using.md): The `using` keyword on declarations, parameters, struct members and imports. 7 rules.
- [Directives and notes](directives.md): The `#` directives (`#run`, `#insert`, `#if`, `#import`, `#load` and others) and `@` notes. 31 rules.
- [The context and allocators](context.md): The implicit `context`, `push_context`, allocators and temporary storage. 16 rules.
- [Compile-time execution and the metaprogram](metaprogram.md): Compile-time execution, the compiler's message loop, workspaces, code nodes and the `Compiler` interface. 20 rules.
- [The build system](build-system.md): Build options, targets, cross-compilation, linking, output files and compiler command-line options. 15 rules.
- [Intrinsics, atomics and assembly](intrinsics.md): Compiler intrinsics, atomic operations, SIMD and inline `#asm`. 7 rules.
- [Errors and diagnostics](errors.md): What the compiler reports as an error, how programs report errors, and the error-return idiom. 12 rules.

## How it is written

The rules are written from claims extracted from public videos, posts and code. Each claim has a source and a place in it; a rule cites the claims it states, up to three. The pages are regenerated as claims arrive; a page is rewritten only when its claims change.

- When sources disagree, the newest dated source wins and only the current behaviour is stated.
- Rules from high-confidence claims are preferred. A medium-confidence claim is used only when nothing better covers the point, and a low-confidence claim is never used alone.
- A claim that states no checkable behaviour is left out, and so is anything the claims do not support.
- Module APIs are not described here; they are cited in the standard library's doc comments.

To regenerate: `PYTHONPATH=tools python3 tools/spec/write_spec.py`. See [sources](../../sources/README.md).
