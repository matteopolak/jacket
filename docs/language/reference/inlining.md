# Inlining

`inline` procedures and calls.

## Declaration

The `inline` keyword is written after `::` in a procedure declaration, before the parameter list. [@jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid, 0:26:15] [@jblow-stream-2020-12-04-compiler-lets-do-math-functions-then, 4:07:05]

A declaration of this form looks as follows. [@jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid, 0:26:15]

```jai
wrap_degrees :: inline (theta: float) -> float {
```

## Inline calls

The `inline` keyword can be placed before a procedure call, including a call that forms part of a larger expression. [@reddit-2026-07-17-can-i-inline-function-callsite-instead-oy3k3as] [@jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math, 2:18:50] [@jblow-stream-2026-07-08-mirror-beam-stream-maybe-pizza, 2:40:31]

The statement below places `inline` before a call to `sin_or_cos` inside a return statement. [@jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math, 2:18:50]

```jai
return inline sin_or_cos(x, true);
```

A procedure value bound to a constant that identifies its procedure can be called inline. [@jblow-stream-2021-10-02-line-must-be-drawn-here-jean, 4:30:16]

## Execution and stack traces

Execution reaches an inline procedure's body by falling through to it, not by a call. [@tsoding-daily-2021-12-30-importance-handling-child-process-exit-status, 0:13:44]

When stack trace nodes are turned on, each inline procedure receives a node of its own. [@jblow-stream-2021-11-14-pre-dinner-compiler-fixing, 1:27:37]

## Procedure pointers

An uninlined copy of an inline procedure may be kept by the compiler, for use when the procedure is referenced through a pointer. [@tsoding-daily-2021-12-27-when-optimization-breaks-your-code, 0:53:54]

## Restrictions

An inline procedure cannot refer to variables that belong to the scope of the enclosing procedure. [@jblow-stream-2021-11-14-pre-dinner-compiler-fixing, 1:26:53]

Inlining does not apply to recursive inline procedures. [@tsoding-daily-2021-12-27-when-optimization-breaks-your-code, 1:03:37]

## Forced inlining

The language does not implement forced inlining, though the compiler type-checks it. [@jblow-stream-2019-01-29-compiler-demo, 1:06:16]
