# Operator overloading

Defining operators for your own types.

## Declaring an overload

An overload begins with `operator`, followed by the operator's name; the rest is written like a procedure. The header then gives its parameters and its result type. Each operator is represented by an identifier; `+` is represented by `plus`. Quoting a procedure's name lets the procedure act as a unary operator or a binary operator. [@jblow-2016-08-23-demo-operator-overloading, 0:03:08] [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 1:15:27] [@jblow-2020-03-30-discussion-making-programming-language-parsers, 2:02:03] [@jblow-stream-2021-11-27-compiler-enhancement-short-morning-stream, 1:07:30] [@jblow-stream-2019-09-04-compiler-progress-report, 0:40:52]

## Overloadable operators

An overload is possible only for an operator the language already provides, and overloading does not alter parsing. Every such operator may be overloaded except a small set that is excluded. Some overloads are also restricted in the values they may return. [@jblow-stream-2019-09-04-working-that-compiler-stuff-3, 1:19:19] [@jblow-stream-2019-09-04-working-that-compiler-stuff-3, 1:19:01] [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4, 0:36:22] [@valentin-ignatev-2026-04-16-ai-jai-future-programming, 0:36:44]

The subscript operator can be overloaded. Its argument is limited to integers, and no other argument type is accepted. [@jblow-clips-2026-10-20-jonathan-blow-why-jai-avoids-fixed, 0:15:47]

## Operand types

User-defined struct types support operator overloading, and overload lookup happens only if one of the operands is a struct. A built-in type such as an integer or a string cannot have operators overloaded for it, and `+` cannot be overloaded for integers. A `+` whose operands have the types `Position3` and `Velocity3` resolves to the `+` of `Vector3`, because both types cast down to `Vector3`. [@jblow-stream-2019-01-29-game-engine-programming-undo-system-rewrite, 0:23:32] [@jblow-stream-2022-01-22-hoax-compiler-ez-sadge, 0:54:00] [@jblow-stream-2019-01-29-game-engine-programming-undo-system-rewrite, 0:23:39] [@jblow-stream-2022-01-22-hoax-compiler-ez-sadge, 0:54:10] [@jblow-stream-2021-11-27-blast-processing, 0:02:02]

```jai
p := pa + pb;
v := va + vb;
```

## Overload selection

When an operator is used, the compiler first checks for one of the two operators and, if no overload is found, checks the other. If `operator plus equals` and `operator plus` both exist, the more specific of the two is selected. Declaring `operator ==` at global scope does not make it visible to other code automatically. [@jblow-stream-2019-11-06-chillaxed-compiler-working-stream, 0:47:34] [@jblow-stream-2021-11-27-compiler-enhancement-short-morning-stream, 1:07:35] [@jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream, 1:13:34]

## Evaluation

Procedure-call rules govern an overloaded operator, because overloads are implemented as procedure calls. Polymorphic matching for overloaded operators is handled the same way as for ordinary procedure calls. Overloading `&&` does not, by default, give short-circuit evaluation. [@jblow-2018-05-29-wrong-turn-part-1, 0:31:53] [@jblow-stream-2019-01-29-compiler-profilin, 0:43:05] [@jblow-2016-08-23-q-operator-overloading, 0:48:07]

## Equality

Overloads of `==` do not call constructors or destructors. Overloading `==` on struct types is not currently supported. [@jblow-stream-2019-01-29-demo-constructors-destructors, 1:27:08] [@jblow-stream-2023-07-13-treemap-viewer-part-5-short-stream, 0:05:32]
