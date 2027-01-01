# Macro declarations, parameters and calls

Declaring a macro, its parameters and arguments, calls and return.

## Declaration

A macro declared at file scope can be called from code written before its declaration, as with any other file-scope declaration.[1]

## Calls

A macro call uses procedure-call syntax; it is not a token-level syntax extension. When an argument goes to a `Code` parameter, it is cast implicitly to `Code`, and the distance of that cast counts toward overload priority.[2][3]

## Arguments

A macro body reaches a variable of its caller only through a backtick or a `Scope`. A macro parameter may be polymorphic. In a varargs list, every argument has the same type unless the type is `Any`.[4][5][6]

## Passing macros to procedures

A macro may be given to a procedure as an argument when the procedure's parameter is a compile-time constant.[7][8]

## Return

A `return` in a macro body leaves only the macro, and execution continues after the call, as with a procedure. `return,invoker` returns from the procedure that called the macro.[9][10][11]

## Placement

A call to a macro that returns a value is an expression, and it can be the condition of an `if`.[12]

[1]: @jblow-clips-2026-09-08-jonathan-blow-who-controls-open-source 0:13:46
[2]: @jblow-stream-2020-12-03-programming 2:03:46
[3]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 2:27:03
[4]: @jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re 1:19:30
[5]: @valigo-2025-10-28-even-amazon-cant-lay-me-off 0:23:40
[6]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 1:02:25
[7]: @jblow-stream-2019-10-01-compiler-programming-better-error-messages 2:18:25
[8]: @reddit-2022-08-19-some-new-questions-about-jai-ikxsnux
[9]: @jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer 4:20:45
[10]: @jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon 2:36:04
[11]: @corpus-commits-2026-12-04-update-big-jai-version-kevinw-peel
[12]: @goldhorizon/focal src/langs/xml.jai:458
