# Lambdas and nested procedures

Anonymous procedures, quick lambdas, nested and local procedures and captures.

## Procedure kinds

Procedures can be anonymous or named. [@jblow-stream-2021-09-16-value, 0:23:15] [@jblow-2017-12-20-compiler-debugging-simplification-dec-2, 0:20:12]

Every method, function and lambda is a procedure. [@jblow-stream-2019-01-29-morning-compiler-work-syntax-tree-location, 0:18:03]

## Lambda expressions

### Form

A lambda expression can be left unnamed, and it can be handed to a function as one of its arguments. [@jblow-stream-2019-01-29-game-engine-programming-compile-time-checks-bhgbcjiaq8, 0:34:56] [@jblow-2017-07-28-checking-print-calls, 0:27:38]

A lambda expression consists of a header and a body, which are handled separately. [@jblow-2017-07-28-checking-print-calls, 0:27:38]

A declaration may name a lambda expression, and that name is kept apart from the lambda's anonymous declaration. [@jblow-2017-07-28-checking-print-calls, 0:27:46]

### Representation and storage

In native executable code, a lambda is represented by a pointer to the memory address of its procedure. [@jblow-2017-06-26-compiler-programming-prep-polymorphism-cleanup, 1:09:40]

A lambda may have local variables that are stored on the heap. [@jblow-stream-2019-01-29-morning-compiler-work-syntax-tree-location, 0:18:14]

A lambda may return values that point into its own scope, and that scope remains alive while those values are live. [@jblow-stream-2019-01-29-morning-compiler-work-syntax-tree-location, 0:19:34]

### Scopes

A lambda has four scopes chained in an inheritance relation: a body scope, a scope for its return declarations, a scope for its argument declarations, and a types scope. [@jblow-stream-2019-01-29-compiler-programming-polymorphism-cleanup, 2:31:46] [@jblow-2017-06-26-compiler-programming-polymorphism-cleanup-1, 2:24:35]

Name lookup inside a lambda body begins in the body scope, skips the return scope, then moves to the argument declarations, followed by the types scope, and finally to enclosing scopes. [@jblow-stream-2019-01-29-compiler-programming-polymorphism-cleanup, 2:32:37] [@jblow-2017-06-26-compiler-programming-polymorphism-cleanup-1, 2:25:29]

A return statement looks up names in the return scope of the lambda. [@jblow-stream-2019-01-29-compiler-programming-polymorphism-cleanup, 2:32:34] [@jblow-2017-06-26-compiler-programming-polymorphism-cleanup-1, 2:25:40]

Values baked into a lambda are also placed in its types scope. [@jblow-stream-2019-01-29-compiler-programming-polymorphism-cleanup, 2:32:45]

A lambda's constants block always sits within some scope. [@jblow-2017-12-20-compiler-debugging-simplification-nov-27-c, 0:17:01] [@jblow-stream-2019-01-29-compiler-debugging-simplification-4, 0:17:49]

When an argument of a lambda defines a polymorph variable, the lambda may take an inferred type and keep a constants block of its own rather than moving those constants into another block. [@jblow-2018-05-29-wrong-turn-part-1, 1:38:49]

### Restrictions

Struct assignment lists do not handle a lambda appearing as an entry. [@jblow-stream-2021-03-24-how-score, 1:19:15]

A block that follows a call cannot currently be used as a lambda's body. [@reddit-2023-02-10-transcript-december-2022-qa-j7ycska]

Declaring a polymorph variable within the block of a lambda is prohibited. [@jblow-stream-2019-01-29-compiler-programming-polymorphism-cleanup, 1:09:03]

Baking is not allowed for a lambda whose last return value is a polymorphic struct, unless a dollar sign is present. [@jblow-2018-05-29-robustness-advanced-polymorphism-cases, 2:21:14]

## Quick lambdas

The `->` operator introduces a quick lambda. [@jblow-stream-2021-11-28-delivering-bitter-herb-people, 2:18:08]

A quick lambda is shorthand for a polymorphic lambda, instantiated for the type of the argument at every call. [@jblow-stream-2019-01-29-demo-constructors-destructors, 0:47:06]

The call below passes a quick lambda whose parameter is `element`. [@jblow-stream-2021-11-28-delivering-bitter-herb-people, 2:18:08]

```jai
array_find(test_array, (element) -> array_find(element.a, 1));
```

A quick lambda may contain more than one return statement. [@jblow-stream-2021-11-28-crank-session-quick-lambda-robustness-maybe, 1:48:17]

The parser can reject a quick lambda declaration written in source, but a syntax tree can be altered to introduce one and then passed in. [@jblow-stream-2021-11-28-crank-session-quick-lambda-robustness-maybe, 0:50:17]

The compiler does not currently type-check quick lambda return arguments. [@jblow-stream-2021-11-28-crank-session-quick-lambda-robustness-maybe, 1:48:31]

## Closures

Anonymous procedures do not capture data automatically. [@jblow-stream-2020-07-23-compiler-pro-gramming-various-operator-stuff-dnzhzhzrjq8, 2:43:43]

Each closure is laid out as a pointer to a procedure together with a pointer to data. [@jblow-clips-2026-11-27-jonathan-blow-how-closures-should-work, 0:05:57]

Closures of every type share one size and look the same from outside. [@jblow-clips-2026-11-27-jonathan-blow-how-closures-should-work, 0:05:57]

A procedure whose parameter is a function pointer accepts different closures without itself becoming polymorphic. [@jblow-clips-2026-11-27-jonathan-blow-how-closures-should-work, 0:06:10]

Both closures and ordinary procedures convert implicitly to the shared function-pointer type. [@jblow-stream-2023-03-29-programming-language-q, 0:31:38]

## Nested procedures

A nested procedure declaration is usable only within the procedure that encloses it, unless it is exported. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 2:33:06] [@jblow-2020-03-30-discussion-making-programming-language-parsers, 1:52:49] [@jblow-stream-2022-03-13-ui-situation, 0:48:22]

A nested procedure can read constant variables of an enclosing scope. [@jblow-stream-2021-11-30-documentapalooza-day-2, 3:09:52]
