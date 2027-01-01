# Error and warning extensions

The errors and warnings `jaic` adds to those of the language.

Extends [Errors and diagnostics](../basics/errors.md) and [Macro expansion and scope](../macros/macro-scope.md).

## Lint warnings

`jaic` also reports [lint warnings](../../reference/lint-rules.md), such as one for an unused variable. It reports deprecated syntax with a warning and still accepts it: the backtick, the `for_expansion` form that uses it, `#place`, and an array literal with a leading dot.

## Backticks outside a macro

`jaic` rejects a backtick outside a macro, and two backticks in a row.

## Typed constants out of range

`jaic` rejects an integer constant that does not fit its declared type, as it does for a variable: `LIMIT : u8 : 1000;` is an error. A hex or binary value may fill the sign bit, so `LOW : s8 : 0x80;` is -128. No source shows what the language does here, so this may change.

## Macros in a struct body

A [macro used in a struct body](../macros/macro-scope.md) is never run. `jaic` therefore rejects anything in it that would only happen when the program runs, such as an assignment, a loop, a `defer`, or a value that isn't constant. No source shows what the language does here, so this may change.
