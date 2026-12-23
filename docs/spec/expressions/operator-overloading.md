# Operator overloading

Defining operators for your own types.

## Declaring an overload

An overload begins with `operator`, followed by the operator itself (`operator +`, `operator []`, `operator +=`); the rest is written like a procedure: a parameter list and a result type.[1][2][3][4][5]

## Overloadable operators

An overload is possible only for an operator the language already has, and overloading does not change parsing. `=` and `.` cannot be overloaded, and some overloads are restricted in the type they return.[6][7][8][9]

The subscript operator `[]` can be overloaded.

## Operand types

User-defined struct types support operator overloading, and an overload is looked up only when one of the operands is a struct. A declaration for built-in types alone is never used, so `+` on two integers stays integer addition.[10][11]

## Overload selection

For a compound assignment such as `a += b`, the compiler first looks for an `operator +=` that fits and, if there is none, uses `operator +`. If both exist, `operator +=` is selected. Likewise `!=` falls back to `operator ==`.[12][13][14]

## Evaluation

An overloaded operator follows the rules of procedure calls, because it is called as a procedure, and polymorphic matching works the same way. An overload of `&&` or `||` is called with both operands evaluated, so it does not short-circuit.[15][16]

[1]: @jblow-2016-08-23-demo-operator-overloading 0:03:08
[2]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 1:15:27
[3]: @jblow-2020-03-30-discussion-making-programming-language-parsers 2:02:03
[4]: @jblow-stream-2021-11-27-compiler-enhancement-short-morning-stream 1:07:30
[5]: @jblow-stream-2019-09-04-compiler-progress-report 0:40:52
[6]: @jblow-stream-2019-09-04-working-that-compiler-stuff-3 1:19:19
[7]: @jblow-stream-2019-09-04-working-that-compiler-stuff-3 1:19:01
[8]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4 0:36:22
[9]: @valentin-ignatev-2026-04-16-ai-jai-future-programming 0:36:44
[10]: @jblow-stream-2019-01-29-game-engine-programming-undo-system-rewrite 0:23:32
[11]: @jblow-stream-2022-01-22-hoax-compiler-ez-sadge 0:54:00
[12]: @jblow-stream-2019-11-06-chillaxed-compiler-working-stream 0:47:34
[13]: @jblow-stream-2021-11-27-compiler-enhancement-short-morning-stream 1:07:35
[14]: @jblow-stream-2023-07-13-treemap-viewer-part-5-short-stream 0:05:32
[15]: @jblow-2018-05-29-wrong-turn-part-1 0:31:53
[16]: @jblow-stream-2019-01-29-compiler-profilin 0:43:05
