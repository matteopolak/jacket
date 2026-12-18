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

Where a message names a file:

- A file inside the folder you ran the tool in prints relative to it (`src/main.jai:4:5`).
- A file of the standard library prints from the library's root, `<stdlib>/Basic/arrays.jai:280:18`, however far the library is from your project.
- A file of another module folder (`-import_dir`, a dependency's folder) prints from that folder, named by the folder: `<vendor>/Json/module.jai:12:3`.
- A file in a folder up to two levels above prints as `../lib/a.jai`; any other file prints with its absolute path.

On a terminal with colors, each file name is a link to the file (OSC 8), so a click or Cmd/Ctrl-click opens it in terminals that support links. The link carries no line or column. With `NO_COLOR`, `--color never`, a pipe, `TERM=dumb` or `-msvc_format` the names are plain text. JSON and language server output keep absolute paths.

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
