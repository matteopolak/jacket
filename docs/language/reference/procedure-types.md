# Procedure types and values

Procedure types, pointers and values.

## Procedure type syntax

A procedure type may name its arguments and state an explicit return type. [@jblow-2014-11-22-working-dependency-stuff, 0:01:42]

```jai
(self: Invader *) -> void
```

An argument in a procedure type may consist of a type alone, with no identifier. [@jblow-stream-2023-07-21-quality-craftsmanship, 1:42:06]

In a procedure type, an empty return list may be omitted, and `(int, int)` then stands for `(int, int) -> ()`. [@reddit-2022-05-23-some-questions-about-jai-i9os9wj]

Procedure type information lists a type for each argument and for the return value. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 2:29:30]

A procedure type can be named with `#type`. [@reddit-2024-12-19-minor-syntax-question-m2v3di7]

```jai
ident11 :: #type (int) -> int;
```

## Procedure signatures

A procedure's signature is always type checked, including when the body is not live. [@jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved, 1:28:47]

A procedure signature may contain polymorphic variables or none of them, and both forms are interchangeable in the language semantics. [@jblow-clips-2024-07-25-jonathan-blow-design-jai, 0:12:46]

## Procedure type identity

Procedures with identical signatures share one procedure type. [@jblow-stream-2021-07-21-discussion-about-notes, 1:51:07]

Procedures of one type can be assigned to each other and keep that type. [@jblow-stream-2021-07-21-discussion-about-notes, 1:34:24]

A return type is not part of a procedure type, so overloads that differ only in return type produce a compilation error when called, even when the target type is known. [@hn-2023-09-03-focus-simple-fast-text-editor-written-37370952]

Default argument values are excluded from a procedure type, so two procedures that take the same arguments can share a type even when their defaults differ. [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 1:47:53]

## Captures

A procedure's capture belongs to its code block, not to its type or its declaration. [@jblow-2014-09-26-programming-language-games-talk-2, 0:53:46]

## Procedure values and pointers

A procedure can be converted into the representation of a C function pointer. [@jblow-stream-2021-10-02-line-must-be-drawn-here-jean, 4:30:01]

A procedure value may be called without applying the inline optimization, even where the compiler cannot inline the procedure. [@jblow-stream-2021-10-02-line-must-be-drawn-here-jean, 4:30:22]

## Procedure pointer validity and checks

The address of a procedure may differ between runs, so a procedure pointer saved to a file can be invalid after a restart. [@jblow-stream-2019-01-29-game-engine-programming-making-undo-data, 0:11:48]

The compiler statically checks that a returned procedure pointer has the expected argument count. [@valigo-2025-01-17-releasing-else-return-macros-today, 2:57:48]
