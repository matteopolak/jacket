# Macros and code values

Macros, `#expand`, `#code` values, backticks and code insertion.

## Macro declarations

A macro is declared like a function and marked with `#expand` for compile-time expansion. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 0:10:08] [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 0:25:02]

A macro expands where it is called by inserting copies of syntax-tree nodes from its body. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 0:44:30] [@jblow-stream-2025-02-22-compiler-refactoring-improving-some-internal, 1:29:10]

Macros have their own local scopes. [@jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon, 2:35:54]

Identifiers inside a hygienic macro follow the macro’s normal scope chain, regardless of where the macro is called. [@jblow-stream-2025-02-22-compiler-refactoring-improving-some-internal, 0:08:43]

A hygienic macro must explicitly export identifiers that should be visible in an enclosing scope. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:30:31]

A backtick in a macro inserts the following item into the surrounding scope. [@valigo-2025-10-22-advanced-jai-metaprogramming, 1:25:47]

## Code values

The `#code` directive marks its contents as code and introduces a value of type `code`. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:28:10] [@valigo-2026-05-19-world-not-ready-jai, 0:08:24]

Code values can be passed as data to functions. [@valigo-2026-05-19-world-not-ready-jai, 0:10:36]

A `#code` value has no runtime meaning. [@reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1, 289]

The compiler checks that code inside `#code` parses, even when it does not execute that code. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:33:04]

Code inserted as a string is parsed, lexed, and type-checked during compilation. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:24:57]

Inserted code remains subject to static type checking. [@valigo-2026-05-19-world-not-ready-jai, 0:10:55]

Jai does not support unquoting nested code chunks or concatenating code chunks together. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:35:30]
