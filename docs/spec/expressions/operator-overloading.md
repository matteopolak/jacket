# Operator overloading

A program can declare what an operator does for its own types.

## Declaring an overload

An overload begins with `operator`, followed by the operator itself (`operator +`, `operator []`, `operator +=`), and the rest is written like a procedure: a parameter list and a result type.[1][2][3][4][5] A binary `+` for a struct is defined with such a declaration, and mismatched argument types for it are an error.[6][7][8][9]

The parser resolves each operator token as either prefix or infix and chooses the operator to match. Each operator is lowered to a call of a procedure.[10][11][12]

`#symmetric` after the parameter list of an operator declaration lets the two operands be given in either order.[6][7][8][9]

An overloaded operator may be polymorphic, and its result type may be computed with `#run`, as in this declaration, which fixes the unit of a product at compile time.[13]

```jai
operator* :: (a: $Q1/Quantity, b: $Q2/Quantity) -> Quantity(#run Q1.UNIT+Q2.UNIT)
```

## Overloadable operators

An overload is possible only for an operator the language already has, and overloading does not change parsing. The assignment operator `=` and `operator .` cannot be overloaded, and some overloads are restricted in the type they return.[14][15][16][17][18][19][20][21]

The subscript operator `[]` can be overloaded.

## Operand types

User-defined struct types support operator overloading, and an overload is looked up only when one of the operands is a struct. A declaration for built-in types alone is never used, so `+` on two integers stays integer addition.[22][23]

## Overload selection

For a compound assignment such as `a += b`, the compiler first looks for an `operator +=` that fits and, if there is none, uses `operator +`; if both exist, `operator +=` is selected. Likewise `!=` falls back to `operator ==`.[24][25][26]

When no `operator *=` exists, `a *= b` therefore uses `operator *` and assigns the result. Using `*` on a type that has no such definition is a compile error.[27][28]

## Evaluation

An overloaded operator is called as a procedure, so it follows the rules of procedure calls, and polymorphic matching works the same way. An overload of `&&` or `||` is called with both operands evaluated, so it does not short-circuit.[29][30]

[1]: @jblow-2016-08-23-demo-operator-overloading 0:03:08
[2]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 1:15:27
[3]: @jblow-2020-03-30-discussion-making-programming-language-parsers 2:02:03
[4]: @jblow-stream-2021-11-27-compiler-enhancement-short-morning-stream 1:07:30
[5]: @jblow-stream-2019-09-04-compiler-progress-report 0:40:52
[6]: @jblow-stream-2021-11-27-blast-processing 0:02:02
[7]: @jblow-stream-2019-01-29-game-engine-programming-animation-stuff 0:27:16
[8]: @tsoding-daily-2024-05-22-this-better-than-templeos 1:34:00
[9]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 6:24:09
[10]: @jblow-2017-01-29-livestream-hotloaded-variable-tweak-file 2:36:04
[11]: @jblow-stream-2021-06-24-bugsnax-little-old-place-where 0:18:13
[12]: @jblow-2016-08-23-demo-operator-overloading 0:06:03
[13]: @jblow-stream-2025-03-19-overtime-contingency-protocol 1:17:10
[14]: @jblow-stream-2019-09-04-working-that-compiler-stuff-3 1:19:19
[15]: @jblow-stream-2019-09-04-working-that-compiler-stuff-3 1:19:01
[16]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4 0:36:22
[17]: @valentin-ignatev-2026-04-16-ai-jai-future-programming 0:36:44
[18]: @jblow-2016-08-23-demo-operator-overloading 0:21:20
[19]: @jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-2 0:50:44
[20]: @valentin-ignatev-2026-04-16-ai-jai-future-programming 0:36:54
[21]: @jblow-2016-08-23-demo-operator-overloading 0:52:39
[22]: @jblow-stream-2019-01-29-game-engine-programming-undo-system-rewrite 0:23:32
[23]: @jblow-stream-2022-01-22-hoax-compiler-ez-sadge 0:54:00
[24]: @jblow-stream-2019-11-06-chillaxed-compiler-working-stream 0:47:34
[25]: @jblow-stream-2021-11-27-compiler-enhancement-short-morning-stream 1:07:35
[26]: @jblow-stream-2023-07-13-treemap-viewer-part-5-short-stream 0:05:32
[27]: @jblow-2016-08-23-demo-operator-overloading 0:11:39
[28]: @jblow-2017-07-30-animation-blending-improvement-1 0:19:26
[29]: @jblow-2018-05-29-wrong-turn-part-1 0:31:53
[30]: @jblow-stream-2019-01-29-compiler-profilin 0:43:05
