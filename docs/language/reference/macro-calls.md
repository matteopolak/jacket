# Macro declarations, parameters and calls

Declaring a macro, its parameters and arguments, calls and return.

## Call syntax and declaration

A macro call uses ordinary function-call syntax. [@jblow-stream-2020-12-03-programming, 2:03:46]

Each macro must be declared ahead of the code that invokes it. [@jblow-clips-2026-09-08-jonathan-blow-who-controls-open-source, 0:13:46]

## Overload selection

A macro is selected in overload resolution by an implicit cast to `code`, and the casting distance of that cast sets overload priority. [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 2:27:03]

## Arguments and parameters

Arguments to a macro are sequences of tokens separated by commas, not expressions that have been parsed. [@tsoding-daily-2024-01-07-you-dont-need-dom, 1:27:55]

Wrapping an expression in parentheses makes a macro take its tokens as a single argument. [@tsoding-daily-2024-01-07-you-dont-need-dom, 1:28:45]

An expression passed to a macro without the `code` directive is type-checked before the expansion takes place. [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 1:10:29]

A parameter can receive code as an AST node instead of an expression. [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 2:11:06]

Macros are automatically polymorphic over their arguments. [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 1:02:25]

A macro passed to a procedure is evaluated inside that procedure when the receiving parameter is declared as compile-time. [@jblow-stream-2019-10-01-compiler-programming-better-error-messages, 2:18:25]

A procedure can receive an anonymous macro and expand it on the values it is given, such as an S64, a string, or a float 32. [@jblow-stream-2019-10-01-compiler-programming-better-error-messages, 2:17:52]

```jai
macro of 7 and macro of hello and macro of minus 63.234
```

## Varargs

A varargs list requires every argument to share one type, unless the type `any` is used. [@jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re, 1:19:30]

## Scope

A variable that a macro declares can be referred to from another function's scope without a backtick prefix. [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 2:13:01]

The variable belongs to the local scope as well as the other function's scope, and the two are linked so that the latter can locate it. [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 2:13:14]

## Return

A `return` inside a macro ends the macro and passes control back to its call site, the same way it does in a function. [@jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer, 4:20:45]
