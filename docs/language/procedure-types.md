# Procedure types and values

Procedure types, pointers and values.

## Procedure type syntax

A procedure type lists its argument types in parentheses and gives the result type after an arrow. An entry in the list may pair a name with a colon and a type, or it may be a type alone with no identifier. The following example shows a procedure type with one named pointer argument and a `void` result. [@jblow-2014-11-22-working-dependency-stuff, 0:01:42] [@jblow-stream-2023-07-21-quality-craftsmanship, 1:42:06]

```jai
(self: Invader *) -> void
```

A function type may leave out an empty result list, so `(int, int)` is shorthand for `(int, int) -> ()`. The following example shows the shortened form, a type that takes two `int` arguments and has no result. [@reddit-2022-05-23-some-questions-about-jai-i9os9wj]

```jai
(int, int)
```

## Named procedure types

A `#type` declaration can name a procedure type, and that name then denotes a function pointer type. The example shows a named procedure type with one `int` argument and an `int` result. [@reddit-2024-12-19-minor-syntax-question-m2v3di7] [@jblow-2018-02-05-super-stream-sunday-q-compiler-debugging, 3:17:36]

```jai
ident11 :: #type (int) -> int;
```

## Procedure signatures

A procedure's signature is type-checked regardless of whether its body is live. A returned procedure pointer is checked statically against the expected number of arguments. [@jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved, 1:28:47] [@valigo-2025-01-17-releasing-else-return-macros-today, 2:57:48]

## Procedure type identity

Procedures sharing a signature share one procedure type. Default argument values are not part of a procedure type, so procedures that differ only in their defaults have the same type. The result type is not part of the identity of a procedure type, so two overloads that differ only by result type produce a compile-time error at the call site, even if the target type is fixed. [@jblow-stream-2021-07-21-discussion-about-notes, 1:51:07] [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 1:47:53] [@hn-2023-09-03-focus-simple-fast-text-editor-written-37370952]

Procedures of the same type can be assigned to one another, and each keeps that type. Procedures whose signatures include polymorphic variables and procedures whose signatures include none are interchangeable under the language semantics. [@jblow-stream-2021-07-21-discussion-about-notes, 1:34:24] [@jblow-clips-2024-07-25-jonathan-blow-design-jai, 0:12:46]

## Procedure values

Procedure values can be taken in a representation that matches a C function pointer. A procedure value may be called with inlining disabled, including when the compiler could not inline it. [@jblow-stream-2021-10-02-line-must-be-drawn-here-jean, 4:30:01] [@jblow-stream-2021-10-02-line-must-be-drawn-here-jean, 4:30:22]

## Type information

Procedure type information records the type of each argument and each result, and is therefore available to compile-time code for both parameters and return values. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 2:29:30] [@judah-2024-07-03-random-compile-time-bindings-generator-jai, 0:02:07]

### Void-pointer procedure entries

Applying `#type_info_procedures_are void_pointers` to a struct of procedures makes each procedure entry in `Type_Info` a void pointer, for use when the specific procedure types are not needed. Procedure names and locations remain available, and the resulting `Type_Info` data is smaller. [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him-ezgdjvmyeh0, 2:56:32] [@jblow-stream-2021-07-28-harvey-dent-can-we-trust-him, 4:37:36]
