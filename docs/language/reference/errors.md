# Errors and diagnostics

What the compiler reports as an error, how programs report errors, and the error-return idiom.

When a call omits a required `size` argument, the compiler reports that the value for `size` is missing. [@stream-archives-65, 3:09:09]

When a declaration is missing a semicolon, the compiler reports that a semicolon is expected after the declaration. [@stream-archives-37, 0:58:32]

The compiler reports the first parse error in a file, then stops parsing that file. [@stream-archives-77, 3:10:18]

While checking an overload that may not match, the compiler suppresses errors and reports one only if no overload matches the call. [@stream-archives-79, 0:45:44]

Redeclaring a variable produces a redeclaration error. [@stream-archives-47, 0:19:48]

When an expression appears in a declaration’s type slot instead of a constant type, the compiler reports that it needs a constant `Type` and identifies the expression’s type. [@stream-archives-1, 0:11:37]

## Reporting Errors

A call to `compiler_report` can abort compilation when the linter finds violations. [@community-videos-9, 0:32:00]

Reporting an error without aborting compilation can still produce an executable that runs. [@community-videos-9, 0:29:30]

## Error Values

Jai represents errors as values. [@community-videos-3, 0:04:43]

Different error types can be represented with an `enum` returned instead of a `bool`. [@reddit-72]

A `struct` can be returned to include more details about an error. [@reddit-72]

After a procedure call that returns an error, return it when it is not `nil`. [@community-videos-7, 0:08:56]
```jai
if error not equals nil return error
```
