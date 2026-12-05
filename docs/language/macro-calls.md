# Macro declarations, parameters and calls

Declaring a macro, its parameters and arguments, calls and return.

## Declaration

Code that uses a macro must come after the macro's declaration. A variable declared inside a macro can be referred to from another function's scope without a backtick prefix. That variable exists in both the local scope and the other function's scope, and the two are linked, which lets the other function's scope locate it. [@jblow-clips-2026-09-08-jonathan-blow-who-controls-open-source, 0:13:46] [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 2:13:01] [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 2:13:14]

## Calls

A macro call uses function-call syntax, not a token-level syntax extension. During overload resolution, a macro is matched through an implicit cast to `code`, and the casting distance of that cast sets its priority. [@jblow-stream-2020-12-03-programming, 2:03:46] [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 2:27:03]

## Arguments

Each macro argument is a run of tokens delimited by commas, and it is not a parsed expression. Wrapping an expression in parentheses makes its tokens count as one argument. Macros are polymorphic in their arguments. In a varargs list, every argument has the same type unless the `any` type is used. [@tsoding-daily-2024-01-07-you-dont-need-dom, 1:27:55] [@tsoding-daily-2024-01-07-you-dont-need-dom, 1:31:38] [@tsoding-daily-2024-01-07-you-dont-need-dom, 1:28:45] [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 1:02:25] [@jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re, 1:19:30]

## Passing macros to procedures

A macro may be given to a procedure as an argument when the procedure's parameter is compile-time, and the procedure evaluates the macro at that point. Anonymous macros can be supplied this way with values of different types. The following line passes three anonymous macros, applied to an S64, a string and a float 32 value. [@jblow-stream-2019-10-01-compiler-programming-better-error-messages, 2:18:25] [@reddit-2022-08-19-some-new-questions-about-jai-ikxsnux] [@jblow-stream-2019-10-01-compiler-programming-better-error-messages, 2:17:52]

```jai
macro of 7 and macro of hello and macro of minus 63.234
```

## Return

A `return` inside a macro exits the macro and continues at the calling site, as it does in a function. A return can also be marked so that it exits the enclosing procedure instead. [@jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer, 4:20:45] [@jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon, 2:36:04] [@jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon, 2:36:13]

## Placement

A macro call cannot appear inside an `if` statement, because the parser performs that check. Macro calls are likewise unsupported inside a `switch`. [@jblow-stream-2020-01-08-saturday-compiler-improvement, 2:33:31] [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 2:40:50]
