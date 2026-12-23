# Macro declarations, parameters and calls

Declaring a macro, its parameters and arguments, calls and return.

## Declaration

A macro declared at file scope can be called from code written before its declaration, as with any other file-scope declaration.[1]

## Calls

A macro call uses procedure-call syntax; it is not a token-level syntax extension. When an argument goes to a `Code` parameter, it is cast implicitly to `Code`, and the distance of that cast counts toward overload priority.[2][3]

## Arguments

Each macro argument is a parsed expression, as in a procedure call. A macro body reaches a variable of its caller only through a backtick or a `Scope`. A macro parameter may be polymorphic. In a varargs list, every argument has the same type unless the type is `Any`.[4][5][6][7][8]

## Passing macros to procedures

A macro may be given to a procedure as an argument when the procedure's parameter is a compile-time constant.[9][10]

## Return

A `return` inside a macro exits the macro and continues at the calling site, as it does in a procedure. `return,invoker` exits the enclosing procedure instead.[11][12][13]

## Placement

A macro call can appear wherever a call to a procedure can: in an `if` or `while` condition, in the subject of an `if ==` case block, and inside a larger expression.[14][15]

[1]: @jblow-clips-2026-09-08-jonathan-blow-who-controls-open-source 0:13:46
[2]: @jblow-stream-2020-12-03-programming 2:03:46
[3]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 2:27:03
[4]: @tsoding-daily-2024-01-07-you-dont-need-dom 1:27:55
[5]: @tsoding-daily-2024-01-07-you-dont-need-dom 1:31:38
[6]: @tsoding-daily-2024-01-07-you-dont-need-dom 1:28:45
[7]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 1:02:25
[8]: @jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re 1:19:30
[9]: @jblow-stream-2019-10-01-compiler-programming-better-error-messages 2:18:25
[10]: @reddit-2022-08-19-some-new-questions-about-jai-ikxsnux
[11]: @jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer 4:20:45
[12]: @jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon 2:36:04
[13]: @jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon 2:36:13
[14]: @jblow-stream-2020-01-08-saturday-compiler-improvement 2:33:31
[15]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 2:40:50
