# Macro declarations, parameters and calls

Declaring a macro, its parameters and arguments, calls and return.

## Declaration

A macro declared at file scope can be called from code written before its declaration, as with any other file-scope declaration. A variable declared inside a macro can be referred to from another function's scope without a backtick prefix. That variable exists in both the local scope and the other function's scope, and the two are linked, which lets the other function's scope locate it.[1][2][3]

## Calls

A macro call uses function-call syntax, not a token-level syntax extension. During overload resolution, a macro is matched through an implicit cast to `code`, and the casting distance of that cast sets its priority.[4][5]

## Arguments

Each macro argument is a run of tokens delimited by commas, and it is not a parsed expression. Wrapping an expression in parentheses makes its tokens count as one argument. Macros are polymorphic in their arguments. In a varargs list, every argument has the same type unless the `any` type is used.[6][7][8][9][10]

## Passing macros to procedures

A macro may be given to a procedure as an argument when the procedure's parameter is compile-time, and the procedure evaluates the macro at that point. Anonymous macros can be supplied this way with values of different types.[11][12][13]

## Return

A `return` inside a macro exits the macro and continues at the calling site, as it does in a function. A return can also be marked so that it exits the enclosing procedure instead.[14][15][16]

## Placement

A macro call can appear wherever a call to a procedure can: in an `if` or `while` condition, in the subject of an `if ==` case block, and inside a larger expression.[17][18]

[1]: @jblow-clips-2026-09-08-jonathan-blow-who-controls-open-source 0:13:46
[2]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 2:13:01
[3]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 2:13:14
[4]: @jblow-stream-2020-12-03-programming 2:03:46
[5]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 2:27:03
[6]: @tsoding-daily-2024-01-07-you-dont-need-dom 1:27:55
[7]: @tsoding-daily-2024-01-07-you-dont-need-dom 1:31:38
[8]: @tsoding-daily-2024-01-07-you-dont-need-dom 1:28:45
[9]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 1:02:25
[10]: @jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re 1:19:30
[11]: @jblow-stream-2019-10-01-compiler-programming-better-error-messages 2:18:25
[12]: @reddit-2022-08-19-some-new-questions-about-jai-ikxsnux
[13]: @jblow-stream-2019-10-01-compiler-programming-better-error-messages 2:17:52
[14]: @jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer 4:20:45
[15]: @jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon 2:36:04
[16]: @jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon 2:36:13
[17]: @jblow-stream-2020-01-08-saturday-compiler-improvement 2:33:31
[18]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 2:40:50
