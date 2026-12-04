# Types

Built-in and user-defined types, arrays, pointers, casts and conversions.

## Arrays

An out-of-bounds access to a fixed-size array can be caught at compile time, while an array whose length is unknown requires a runtime check. [@stream-archives-48, 1:32:03]

Array counts use `s64`. [@reddit-40]

A dynamic array stores an allocator and its current capacity in addition to its data and count. [@community-videos-9, 0:25:21]

The `[..]` syntax declares a dynamically sized array. [@hn-16]

An `if` condition on an array checks whether its count is nonzero. [@community-videos-9, 0:26:40]

Jai currently does not allow arrays to be compared with `==`. [@reddit-71]

## Pointers and casts

Jai dereferences a pointer with the `*` operator. [@community-videos-4, 0:30:41]

A void pointer implicitly casts other pointers. [@stream-archives-78, 0:48:02]

A cast uses the syntax `cast(DestinationType, expression)`. [@reddit-86]

The `xx` operator converts an expression to a destination type inferred by the compiler. [@reddit-86]

The `!!` operator converts an integer to `bool`, with any nonzero value becoming true. [@reddit-48]

## Types and inference

Jai can infer a declaration's type when no type is specified. [@community-videos-9, 0:15:49]

Jai treats types as values that can be passed to procedures. [@community-videos-4, 0:07:22]

Types of values must be known at compile time. [@community-videos-4, 0:14:35]

Type aliases that resolve to the same underlying type do not create distinct types for type checking. [@stream-archives-12, 2:22:20]

Jai provides runtime and compile-time type reflection through type info structs. [@community-videos-4, 0:17:50]

A type can be cast to its type info because the type is a constant. [@community-videos-10, 4:13:51]
