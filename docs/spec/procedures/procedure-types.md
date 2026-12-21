# Procedure types and values

Procedure types, pointers and values.

## Procedure type syntax

A procedure type is written as an argument list, then `->`, then a return type. Its arguments may be named, and the return type may be stated explicitly. An argument may also consist only of a type, with no identifier. The empty return list can be dropped, so `(int, int)` is a short way of writing a procedure type with two `int` arguments and no return value.[1] The following procedure type has an argument named `self` of type `Invader *` and returns `void`.[2][3]

```jai
(self: Invader *) -> void
```

## Procedure type declarations

A `#type` declaration can name a procedure type. In the declaration below, `ident11` is a procedure type with one `int` argument and an `int` return type.[4]

```jai
ident11 :: #type (int) -> int;
```

## Procedure type identity

Two procedures whose signatures agree share one procedure type. Default values of arguments are excluded from procedure types, so procedures that differ only in those defaults can share a type. A signature may have polymorphic arguments or none, and procedures of either kind are interchangeable under the language semantics. Procedures of one type can be assigned to one another, and the assigned value keeps that same type.[5][6][7][8]

The return type does not contribute to the identity of a procedure type. Overloads that vary solely in their result type produce a compile error when called, even if the type expected at the destination is known. Procedure type information records each argument's type and each return type. Return types therefore appear in that information even though they are not part of procedure type identity.[9][10]

## Captures

A capture belongs to the code block of a procedure. It sits outside both the procedure type and the procedure's declaration.[11]

## Procedure values and pointers

A procedure value may be taken in a form that corresponds to a C function pointer. A procedure value can be invoked without inlining, even if the compiler cannot inline the call.[12][13]

## Static checks

A procedure signature is type checked even when its body is not live. The compiler also verifies statically that a returned procedure pointer has the expected number of arguments.[14][15]

[1]: @reddit-2022-05-23-some-questions-about-jai-i9os9wj
[2]: @jblow-2014-11-22-working-dependency-stuff 0:01:42
[3]: @jblow-stream-2023-07-21-quality-craftsmanship 1:42:06
[4]: @reddit-2024-12-19-minor-syntax-question-m2v3di7
[5]: @jblow-stream-2021-07-21-discussion-about-notes 1:51:07
[6]: @jblow-2017-01-31-game-engine-programming-console-commands-cool 1:47:53
[7]: @jblow-clips-2024-07-25-jonathan-blow-design-jai 0:12:46
[8]: @jblow-stream-2021-07-21-discussion-about-notes 1:34:24
[9]: @hn-2023-09-03-focus-simple-fast-text-editor-written-37370952
[10]: @jblow-stream-2020-06-22-programming-discussion-making-programming 2:29:30
[11]: @jblow-2014-09-26-programming-language-games-talk-2 0:53:46
[12]: @jblow-stream-2021-10-02-line-must-be-drawn-here-jean 4:30:01
[13]: @jblow-stream-2021-10-02-line-must-be-drawn-here-jean 4:30:22
[14]: @jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved 1:28:47
[15]: @valigo-2025-01-17-releasing-else-return-macros-today 2:57:48
