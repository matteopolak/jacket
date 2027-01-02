# Procedure types and values

A procedure type is written as a signature, and a value of it refers to a procedure.

## Procedure type syntax

A procedure type is written as a parameter list, then `->`, then the return types. Parameters may be named or consist only of a type, and the return list can be dropped, so `(int, int)` is a procedure type with two `int` parameters and no return value.[1] This type has a parameter `self` of type `*Invader` and returns `void`.[2][3]

```jai
(self: *Invader) -> void
```

## Procedure type declarations

A `#type` declaration can name a procedure type. Here `ident11` is a procedure type with one `int` argument and an `int` return type.[4]

```jai
ident11 :: #type (int) -> int;
```

## Procedure type identity

Two procedures whose signatures agree share one procedure type. Default values are not part of a procedure type, so procedures that differ only in defaults share a type and can be assigned to the same variable.[5][6][7]

The return type is part of a procedure type, so two procedure types that differ only in their results are different types. A call is matched by its arguments alone, so declaring two procedures that differ only in their results is an error. Procedure type information records each argument's type and each return type.[8][9]

## Procedure values and pointers

A procedure value corresponds to a C function pointer. A call through a procedure value is an ordinary call, which the compiler does not inline.[10][11]

## Static checks

A procedure signature is type checked whether or not its body is used. The compiler also checks statically that a returned procedure pointer has the expected number of parameters.[12][13]

[1]: @reddit-2022-05-23-some-questions-about-jai-i9os9wj
[2]: @jblow-2014-11-22-working-dependency-stuff 0:01:42
[3]: @jblow-stream-2023-07-21-quality-craftsmanship 1:42:06
[4]: @reddit-2024-12-19-minor-syntax-question-m2v3di7
[5]: @jblow-stream-2021-07-21-discussion-about-notes 1:51:07
[6]: @jblow-2017-01-31-game-engine-programming-console-commands-cool 1:47:53
[7]: @jblow-stream-2021-07-21-discussion-about-notes 1:34:24
[8]: @hn-2023-09-03-focus-simple-fast-text-editor-written-37370952
[9]: @jblow-stream-2020-06-22-programming-discussion-making-programming 2:29:30
[10]: @jblow-stream-2021-10-02-line-must-be-drawn-here-jean 4:30:01
[11]: @jblow-stream-2021-10-02-line-must-be-drawn-here-jean 4:30:22
[12]: @jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved 1:28:47
[13]: @valigo-2025-01-17-releasing-else-return-macros-today 2:57:48
