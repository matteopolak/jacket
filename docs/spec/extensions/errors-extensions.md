# Error and warning extensions

The warnings `jaic` adds to those of the language.

Extends [Errors and diagnostics](../basics/errors.md).

## Lint warnings

`jaic` also reports [lint warnings](../../reference/lint-rules.md), such as one for an unused variable. It reports deprecated syntax with a warning and still accepts it: the backtick, the `for_expansion` form that uses it, `#place`, and an array literal with a leading dot.

## Backticks outside a macro

`jaic` rejects a backtick outside a macro, and two backticks in a row.
