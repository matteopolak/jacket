# Constants

Constant declarations, compile-time constants and `is_constant`.

## Declaration syntax

A declaration written with `::` defines a named constant, and it stays constant when its value refers to other declarations. The value follows `::`, which follows the name. The block below declares `NUM_COLUMNS` as 4.[1][2]

```jai
NUM_COLUMNS :: 4;
```

The value may be a parenthesized expression. The block below declares `ASPECT` as the quotient of 224.0 and 288.0.[3]

```jai
ASPECT :: (224.0 / 288.0);
```

### Explicit type

A constant with an explicit type is written as `NAME : type : value`, where the second colon separates the type from the value. The block below declares `MARGIN_X` as a constant of type `s32` with the value 7.[4][5][6]

```jai
MARGIN_X : s32 : 7;
```

The `::` operator can also give a constant an explicit type, with a struct literal as the value. The block below declares `HEIGHT_OFFSET` as a `Vector3` constant whose field `Z` is 1.1.[7]

```jai
HEIGHT_OFFSET :: Vector3.{Z=1.1};
```

## Kinds and types

A constant can name a static value, an enum, a struct, or a procedure. Each entry in a constants block is a declaration.[8][9]

When the expression of a constant declaration introduces a new type, the type of the constant is `type`. A numeric constant's type can be inferred from an argument passed to a call.[10][11]

## Placement and use before declaration

In imperative scopes, a constant declaration may appear at the bottom of the scope or at any other point in it. Timeliness does not apply to constant expressions, so inside a procedure a constant can be referenced before its lexical position.[12][13]

## Substitution and folding

At compile time, every use of a constant's name is replaced by the constant's value. After declaration, a constant's value cannot be altered.[14][15]

Arithmetic on constants is folded by the compiler, so a constant multiplication inside a procedure is computed at compile time instead of at run time. String and array values are folded too. A member read from a struct literal cannot appear in a constant expression.[16][17][18]

## Scope and compile-time parameters

Constants and global variables are in scope across the whole code file, including code files that this file loads. A procedure can read a constant in scope without taking it as a parameter. A procedure can require that a given value be available at compile time, and that value may then be used in a later constant expression.[19][20][21]

## `is_constant`

The built-in `is_constant(expression)` yields true when an expression is a compile-time constant and false for a value that is not one. Applied to a `bool` cast of `S1`, a fixed array, it yields true; applied to a `bool` cast of `S2`, a runtime array, it yields false.[22][23]

## Errors

Every constant declaration requires a value that is itself constant; when the expression on the right is not constant, the compiler reports an error for that declaration. The same error is reported wherever a constant is expected and a non-constant declaration is found instead.[24][25][26] A constant declared in a procedure body is checked even when nothing uses it.

[1]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 7:37:34
[2]: @jblow-stream-2022-03-13-ui-situation 2:16:42
[3]: @jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid-yejcsohslr0 0:29:43
[4]: @jblow-stream-2025-02-11-ocean-man 1:16:20
[5]: @valigo-2026-05-19-world-not-ready-jai 0:02:26
[6]: @reddit-2020-05-01-jai-faq-gbp7bv
[7]: @jblow-stream-2025-04-19-ball-passing 1:15:36
[8]: @data-types-variables-2026-11-20-learning-jai-programming-episode-3 0:30:24
[9]: @jblow-stream-2019-09-04-compiler-restructuration 1:42:17
[10]: @jblow-stream-2019-09-04-compiler-cleanups-restructurings 1:35:45
[11]: @jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-2 2:22:40
[12]: @jblow-stream-2023-07-20-compiler-situation 1:24:38
[13]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 1:44:58
[14]: @data-types-variables-2026-11-20-learning-jai-programming-episode-3 0:21:04
[15]: @data-types-variables-2026-11-20-learning-jai-programming-episode-3 0:29:32
[16]: @jblow-stream-2019-09-04-compiler-pro-gramming-important-safety-features 0:12:10
[17]: @tsoding-daily-2023-04-05-most-powerful-idea-computer-graphics 0:16:49
[18]: @jblow-stream-2025-02-20-compiler-work 1:00:45
[19]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 1:23:36
[20]: @jblow-stream-2020-12-03-programming-compiler-improvementing-also-chai 3:43:45
[21]: @jblow-stream-2019-01-29-compiler-demo 0:20:52
[22]: @jblow-2018-02-13-demo-arguments-after-varargs-array-bool 0:08:28
[23]: @jblow-stream-2019-01-29-compiler-demo 0:19:59
[24]: @jblow-stream-2019-01-29-compiler-programming-2 1:47:00
[25]: @jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep 2:58:05
[26]: @jblow-2018-01-07-bug-fix-program-print-work 0:00:36
