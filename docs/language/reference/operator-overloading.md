# Operator overloading

Defining operators for your own types.

## Declaration

Overloads are written with the keyword `operator`, and each one is defined the way a procedure is. [@jblow-2016-08-23-demo-operator-overloading, 0:03:08]

The start of an `==` overload for type `A` has this form. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 1:15:27]

```jai
operator== :: (a1 : A, a2 : A) -> bool {
```

An overloaded operator is handled as a procedure call, so its polymorphic matching follows the procedure-call rules. [@jblow-stream-2019-01-29-compiler-profilin, 0:43:05]

## Operator names

A custom operator may be given any name. [@jblow-2016-08-23-demo-operator-overloading, 0:36:17]

A procedure whose name is quoted can serve as a unary or binary operator. [@jblow-stream-2019-09-04-compiler-progress-report, 0:40:52]

Each operator is identified by a name, so the operator `+` is named `plus`, and overloads of `operator plus` may be defined. [@jblow-2020-03-30-discussion-making-programming-language-parsers, 2:02:03] [@jblow-stream-2021-11-27-compiler-enhancement-short-morning-stream, 1:07:30]

Overloading is allowed for any operator except a small set that cannot be overloaded, and some overloads are constrained in what they may return. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4, 0:36:22] [@valentin-ignatev-2026-04-16-ai-jai-future-programming, 0:36:44]

## Overloadable types

User-defined struct types can have their operators overloaded, while built-in types such as integers and strings cannot. [@jblow-stream-2019-01-29-game-engine-programming-undo-system-rewrite, 0:23:32] [@jblow-stream-2019-01-29-game-engine-programming-undo-system-rewrite, 0:23:39]

Overload lookup happens only when one of the operands has a struct type. [@jblow-stream-2022-01-22-hoax-compiler-ez-sadge, 0:54:00]

## Overload resolution

When both an `operator plus equals` and an `operator plus` are defined, the more specific one is selected. [@jblow-stream-2021-11-27-compiler-enhancement-short-morning-stream, 1:07:35]

For overload resolution, the compiler first checks one operator and then the other when the first is not found. [@jblow-stream-2019-11-06-chillaxed-compiler-working-stream, 0:47:34]

A global `operator ==` declaration does not become visible to other code on its own. [@jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream, 1:13:34]

## Specific operators

The equals operator does not invoke constructors or destructors. [@jblow-stream-2019-01-29-demo-constructors-destructors, 1:27:08]

The language does not currently support the equals operator on structs. [@jblow-stream-2023-07-13-treemap-viewer-part-5-short-stream, 0:05:32]

The subscript operator may be overloaded, and its argument must be an integer. [@jblow-clips-2026-10-20-jonathan-blow-why-jai-avoids-fixed, 0:15:47]

An overload of `&&` does not short-circuit by default. [@jblow-2016-08-23-q-operator-overloading, 0:48:07]

## Errors

Misuse of an overloaded operator can, under some conditions, produce an error message that does not help. [@jblow-stream-2019-01-29-sunday-night-error-message-improvement-stream, 0:09:21]
