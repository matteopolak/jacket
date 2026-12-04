# Errors and diagnostics

What the compiler reports as an error, how programs report errors, and the error-return idiom.

When a call omits a required `size` argument, the compiler reports that the value for `size` is missing. [@jblow-stream-2020-01-07-metaprogramming-stuff-2, 3:09:09]

When a declaration is missing a semicolon, the compiler reports that a semicolon is expected after the declaration. [@jblow-stream-2019-01-29-compiler-work-improving-recent-error-message, 0:58:32]

The compiler reports the first parse error in a file, then stops parsing that file. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 3:10:18]

While checking an overload that may not match, the compiler suppresses errors and reports one only if no overload matches the call. [@jblow-stream-2023-01-30-compiler-situation, 0:45:44]

Redeclaring a variable produces a redeclaration error. [@jblow-stream-2021-03-21-programming-smaller-compiler-fixes-just-hanging, 0:19:48]

When an expression appears in a declaration’s type slot instead of a constant type, the compiler reports that it needs a constant `Type` and identifies the expression’s type. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 0:11:37]

## Reporting Errors

A call to `compiler_report` can abort compilation when the linter finds violations. [@valigo-2026-06-16-power-simplicity-jai, 0:32:00]

Reporting an error without aborting compilation can still produce an executable that runs. [@valigo-2026-06-16-power-simplicity-jai, 0:29:30]

## Error Values

Jai represents errors as values. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 0:04:43]

Different error types can be represented with an `enum` returned instead of a `bool`. [@reddit-2025-05-19-how-are-errors-idiomatically-predominantly-mt4j1co]

A `struct` can be returned to include more details about an error. [@reddit-2025-05-19-how-are-errors-idiomatically-predominantly-mt4j1co]

After a procedure call that returns an error, return it when it is not `nil`. [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 0:08:56]
```jai
if error not equals nil return error
```
