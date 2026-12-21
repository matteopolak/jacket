# Inlining

`inline` procedures and calls.

## Declaration

An inline procedure is declared by writing the `inline` keyword between `::` and the parameter list. The example declares `wrap_degrees`, which takes a `float` and returns a `float`, as an inline procedure.[1]

```jai
wrap_degrees :: inline (theta: float) -> float {
```

## Calls

Writing `inline` before a procedure call marks that call for inlining. The keyword can also be applied to a call that appears inside a larger expression. The example marks the call to `sin_or_cos` in a return statement as inline.[2][3][4]

```jai
return inline sin_or_cos(x, true);
```

## Behaviour

A call to an inline procedure does not pass control to a separate copy of the procedure's body. Execution continues directly into the body at the point of the call.[5]

## Constant procedures and pointers

A procedure value bound to a constant that identifies a specific procedure can be called inline. When a procedure is taken as a pointer, the compiler may keep a non-inlined version of it and use that version for the pointer.[6][7]

## Limitations

An inline procedure cannot use variables from the scope of the procedure that encloses it. Inlining does not work for recursive inline procedures. Forced inlining is not implemented, although the compiler type-checks it.[8][9][10]

[1]: @jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid 0:26:15
[2]: @reddit-2026-07-17-can-i-inline-function-callsite-instead-oy3k3as
[3]: @jblow-stream-2026-07-08-mirror-beam-stream-maybe-pizza 2:40:31
[4]: @jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math 2:18:50
[5]: @tsoding-daily-2021-12-30-importance-handling-child-process-exit-status 0:13:44
[6]: @jblow-stream-2021-10-02-line-must-be-drawn-here-jean 4:30:16
[7]: @tsoding-daily-2021-12-27-when-optimization-breaks-your-code 0:53:54
[8]: @jblow-stream-2021-11-14-pre-dinner-compiler-fixing 1:26:53
[9]: @tsoding-daily-2021-12-27-when-optimization-breaks-your-code 1:03:37
[10]: @jblow-stream-2019-01-29-compiler-demo 1:06:16
