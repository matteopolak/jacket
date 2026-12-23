# Constants

Constant declarations, compile-time constants and `is_constant`.

## Declaration syntax

A declaration written with `::` defines a named constant: the name comes first, then `::`, then the value. The value may refer to other constants. The block below declares `NUM_COLUMNS` as 4.[1][2]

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

A `::` constant takes its type from its value, which may be a struct literal. The block below declares `HEIGHT_OFFSET` as a `Vector3` constant whose field `Z` is 1.1.[7]

```jai
HEIGHT_OFFSET :: Vector3.{Z=1.1};
```

## Kinds and types

A constant can name a value, an enum, a struct or a procedure.[8][9]

When the value of a constant declaration is a new type, the type of the constant is `Type`.[10]

## Placement and use before declaration

In imperative code, a constant declaration may appear at the end of the scope or at any other point in it. Statement order does not apply to constants, so inside a procedure a constant can be used before the line that declares it.[11][12]

## Substitution and folding

At compile time, every use of a constant's name is replaced by the constant's value. A constant's value cannot be changed.[13][14]

Arithmetic on constants is folded by the compiler, so a constant multiplication inside a procedure is computed at compile time instead of at run time. String and array values are folded too. A member read from a constant struct literal is constant.[15][16][17]

## Scope and compile-time parameters

Constants and global variables declared in a file are in scope across the whole file, including in the files it loads. A procedure can read them without taking them as parameters. A procedure can also require that a parameter be known at compile time, and then use it in a constant expression.[18][19][20]

## `is_constant`

The built-in `is_constant(expression)` is true when the expression is a compile-time constant and false otherwise. A cast of a fixed-size array to `bool` is a constant, since its length is; a cast of a resizable array variable is not.[21][22]

## Errors

The value of a constant declaration must itself be constant, and the compiler reports an error when it is not. The same error is reported wherever a constant is expected and a variable is found.[23][24][25] A constant declared in a procedure body is checked even when nothing uses it.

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
[11]: @jblow-stream-2023-07-20-compiler-situation 1:24:38
[12]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 1:44:58
[13]: @data-types-variables-2026-11-20-learning-jai-programming-episode-3 0:21:04
[14]: @data-types-variables-2026-11-20-learning-jai-programming-episode-3 0:29:32
[15]: @jblow-stream-2019-09-04-compiler-pro-gramming-important-safety-features 0:12:10
[16]: @tsoding-daily-2023-04-05-most-powerful-idea-computer-graphics 0:16:49
[17]: @jblow-stream-2025-02-20-compiler-work 1:00:45
[18]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 1:23:36
[19]: @jblow-stream-2020-12-03-programming-compiler-improvementing-also-chai 3:43:45
[20]: @jblow-stream-2019-01-29-compiler-demo 0:20:52
[21]: @jblow-2018-02-13-demo-arguments-after-varargs-array-bool 0:08:28
[22]: @jblow-stream-2019-01-29-compiler-demo 0:19:59
[23]: @jblow-stream-2019-01-29-compiler-programming-2 1:47:00
[24]: @jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep 2:58:05
[25]: @jblow-2018-01-07-bug-fix-program-print-work 0:00:36
