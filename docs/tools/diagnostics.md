# Reading and controlling diagnostics

`jaic`, `jailint`, `jaifmt` and `jailsp` shape every message the same way: a headline with a code, the place in your source, notes that say why and a help line that says what to try.

```text
bounds.jai:4:5: error[runtime-error]: runtime error: array bounds check failed: index 3 is outside an array of 3 elements
        return scores[i];
        ^^^^^^^^^^^^^^^^
note: call stack (innermost first):
    `score` at bounds.jai:4
    `main` at bounds.jai:9
help: valid indices are 0 up to the array's count minus one; check the index or the array's length first
```

The code in brackets stays the same when the wording is improved, so it's what you search for, silence or turn into an error. `jacket explain type-mismatch` says what a code means, with an example, and `jacket explain` on its own lists them all.

## Warnings and their levels

Warnings print before any error and don't change the exit status. `-A <code>` hides one, `-W <code>` shows it, which is the default, and `-D <code>` makes it an error, with the last flag winning. A flag can name one rule, a category of rules or `compiler`, and `-D warnings` makes all of them errors. For a whole project, set levels in the `[lint]` table of [`jacket.toml`](jacket.md#jackettoml), with `[[lint.overrides]]` for particular paths, and for one finding write `// jailint: allow(rule)` next to it. The [jailint page](jailint.md) explains each form and the [rule list](../reference/lint-rules.md) has every rule. A few warnings are about the build as a whole and point at no source, such as `unapplied-build-profile` (a profile changed a setting that no workspace ever received through `apply_build_profile`), and they take the same flags.

Naming something a module declares under `#scope_module` as `Module.name` from outside the module draws `module-private-name`; a file in the module's own folder, at any depth, counts as inside. The name still resolves for now; use what the module exports instead.

## Fixes and other details

A fix is a suggested edit. The terminal shows it as a small diff (`-` removed, `+` added, `~` changed), editors and the playground offer it as a quick fix and `jailint --fix` applies the safe ones.

An error found while expanding a macro is reported at the macro call, with a note naming the macro and the line in its body, though an error in your own argument stays on the argument. When no overload accepts a call, you're told how many there are and shown at most three that nearly matched, each with why it didn't, such as a pointer level too many.

## Colors and layout

`--color auto|always|never` chooses. `NO_COLOR` turns colour off, `CLICOLOR_FORCE` or `FORCE_COLOR` turn it on and `TERM=dumb` gives plain text, as does a pipe, while the playground and editors always get plain text. With colour on, the code under a message is coloured by token. `JAIC_DIAGNOSTICS=plain|ascii|unicode` forces a layout (a UTF-8 locale or Windows Terminal picks `unicode` on a terminal), and `-msvc_format` prints the `file(line,col)` form that Visual Studio reads.

File names are kept short. A file under the folder you ran the tool in is relative to it (`src/main.jai:4:5`), a standard library file is named from the library's root (`<stdlib>/Basic/arrays.jai:280:18`), a file from another module folder is named from that folder (`<vendor>/Json/module.jai:12:3`), one up to two levels above is `../lib/a.jai`, and anything else is absolute. In a colour terminal each name is also a link to the file, without the line and column, for terminals that open links. JSON and language server output keep absolute paths.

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

A runtime check that fails in a compiled program prints what the interpreter would, call stack included ([stack traces](stack-traces.md)).
