# Reading and controlling diagnostics

Every message from `jaic`, `jailint`, `jaifmt` and `jailsp` has the same shape: a headline with a code, the place in your source, notes that say why, and a help line that says what to try.

```text
bounds.jai:4:5: error[runtime-error]: runtime error: array bounds check failed: index 3 is outside an array of 3 elements
note: call stack (innermost first):
    `get` at bounds.jai:4
    `main` at bounds.jai:9
help: valid indices are 0 up to the array's count minus one; check the index or the array's length first
```

The code in brackets (`runtime-error`) never changes when the wording does, so you can use it to look a message up, change its level or silence it.

## Looking up a code

`jacket explain type-mismatch` prints what a code means, with an example. `jacket explain` with no argument lists every code.

## Warnings and their levels

A warning prints before any error and does not change the exit status unless you make it an error.

- `-A <code>` hides a warning, `-W <code>` shows it (the default) and `-D <code>` makes it an error. The last flag wins.
- `-D warnings` makes every warning an error.
- A flag can name one rule, a category of rules or `compiler`.
- `[lint]` in [`jacket.toml`](jacket.md#jackettoml) sets levels for the project, and `[[lint.overrides]]` sets them for some paths.
- `// jailint: allow(rule)` silences one finding in place. The [jailint page](jailint.md) explains each form, and the [rule list](../reference/lint-rules.md) shows every rule.

Warnings about the build as a whole, such as `unapplied-build-profile` (a build profile changed a setting but no workspace received it through `apply_build_profile`), have no source location. They take the same flags.

## Fixes

A fix is a suggested edit. The terminal shows it as a small diff (`-` removed, `+` added, `~` changed), and the editor and the playground offer it as a quick fix. `jailint --fix` applies the safe ones.

## Where a macro error points

An error found while expanding a macro is reported at the macro call, with a note naming the macro and the line in its body. Errors in your own arguments keep their own place.

## Overload errors

When no overload accepts a call, the message gives the number of overloads and notes at most three candidates, each with the reason it nearly matched, such as a pointer level apart.

## Colors and layout

- `--color auto|always|never` chooses colors. `NO_COLOR` turns them off, and `CLICOLOR_FORCE` or `FORCE_COLOR` turn them on. `TERM=dumb` gives plain text.
- With colors on, the Jai code under a message is colored by token.
- `JAIC_DIAGNOSTICS=plain|ascii|unicode` forces a layout. A UTF-8 locale or Windows Terminal picks `unicode` on a terminal. `-msvc_format` prints the `file(line,col)` form Visual Studio understands.
- A pipe gets plain text, and the playground and the editor always do.

File names are relative to the folder you ran the tool in. Files of the standard library print as `<stdlib>/Basic/arrays.jai`.

## Exit status

| Tool | Code | Meaning |
| --- | --- | --- |
| `jaic` | 0 | success; with `-interp`, the program's own status |
| `jaic` | 1 | a compile, runtime, build or link error |
| `jaic` | 2 | a mistake on the command line |
| `jaic` | 3 | the program has no `main` |
| `jaic` | 120 | the memory limit (`JAIC_MEMORY_LIMIT`) was reached |
| `jaic` | 121 | native code crashed under the interpreter |
| `jaic` | 101 | an internal error |
| `jailint` | 1 | a `deny` finding |
| `jailint` | 2 | a mistake on the command line or in `jacket.toml` |

Runtime check failures in compiled programs print the same text as the interpreter, with a call stack ([stack traces](stack-traces.md)).

## Writing diagnostics

The style guide and the structure behind these messages are in [compiler diagnostics](../maintainers/compiler/diagnostics.md).
