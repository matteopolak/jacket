# Types

Built-in and user-defined types, arrays, pointers, casts and conversions.

## Arrays

An out-of-bounds access to a fixed-size array can be caught at compile time, while an array whose length is unknown requires a runtime check. [@jblow-stream-2019-09-04-4th-compily-compiler-programming-xkf9n3f5lby, 1:32:03]

Array counts use `s64`. [@reddit-2023-02-10-transcript-december-2022-qa-j7yhgr7]

A dynamic array stores an allocator and its current capacity in addition to its data and count. [@valigo-2026-06-16-power-simplicity-jai, 0:25:21]

The `[..]` syntax declares a dynamically sized array. [@hn-2023-09-03-focus-simple-fast-text-editor-written-37369342]

An `if` condition on an array checks whether its count is nonzero. [@valigo-2026-06-16-power-simplicity-jai, 0:26:40]

Jai currently does not allow arrays to be compared with `==`. [@reddit-2025-05-19-why-dont-jai-users-share-their-mt38wxd]

## Pointers and casts

Jai dereferences a pointer with the `*` operator. [@valigo-2026-05-19-world-not-ready-jai, 0:30:41]

A void pointer implicitly casts other pointers. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 0:48:02]

A cast uses the syntax `cast(DestinationType, expression)`. [@reddit-2026-03-13-how-would-you-describe-compare-jais-oa6a9hu]

The `xx` operator converts an expression to a destination type inferred by the compiler. [@reddit-2026-03-13-how-would-you-describe-compare-jais-oa6a9hu]

The `!!` operator converts an integer to `bool`, with any nonzero value becoming true. [@reddit-2024-02-20-can-booleans-be-declared-as-0-krc9zlx]

## Types and inference

Jai can infer a declaration's type when no type is specified. [@valigo-2026-06-16-power-simplicity-jai, 0:15:49]

Jai treats types as values that can be passed to procedures. [@valigo-2026-05-19-world-not-ready-jai, 0:07:22]

Types of values must be known at compile time. [@valigo-2026-05-19-world-not-ready-jai, 0:14:35]

Type aliases that resolve to the same underlying type do not create distinct types for type checking. [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 2:22:20]

Jai provides runtime and compile-time type reflection through type info structs. [@valigo-2026-05-19-world-not-ready-jai, 0:17:50]

A type can be cast to its type info because the type is a constant. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 4:13:51]
