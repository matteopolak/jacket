# jaifmt

> [!NOTE]
> This project is unofficial and is not affiliated with or endorsed by Thekla, Inc. or the official Jai project.

The code formatter for [Jai](https://en.wikipedia.org/wiki/Jai_(programming_language)) in the [Jacket](../README.md) toolchain. It is written in Jai.

```sh
jacket fmt src/                    # format every .jai file under src/, in place
jacket fmt --check src/            # only list the files that would change (exit 1 if any)
jacket fmt --stdin < in.jai        # format standard input, for editors
```

`jacket fmt` runs jaifmt with exactly these arguments, and formats the whole project when you give no path; the standalone `jaifmt` binary takes the same ones.

## What it does

jaifmt gives the same output however the input was spaced. It puts one statement on each line and each block body on its own lines, joins `{` to the line it opens, fixes indentation, and leaves either no space or one space between tokens. Running it twice changes nothing.

It keeps what you chose on purpose: your comments, your blank lines (up to a limit) and where you broke a long expression. It never re-wraps long lines. A comma after the last item of a list lays it out one item per line; without it, a list written over several lines is joined when it fits `max-width`.

It can't change what your program means. Before writing a file, jaifmt lexes its own output and compares it with the input. If any token or comment differs, it leaves the file alone and reports an error. A file that doesn't lex, has unbalanced brackets or nests brackets more than 1000 deep is also left alone.

To keep a region exactly as written, put it between `// jaifmt: off` and `// jaifmt: on`. Strings, here-strings and `#asm` blocks are always kept byte for byte.

## Install

jaifmt comes with every Jacket install, next to `jaic`, `jailsp` and `jailint`:

```sh
brew install matteopolak/tap/jacket
```

The [main README](../README.md#usage) lists the other ways to install.

**Editors:** the [VS Code extension](../docs/editors/vscode-extension.md) and [jacket.nvim](../editors/nvim/README.md) format with jaifmt. In any other editor, set `jaifmt --stdin` as the external formatter.

## Options

| Option | Effect |
| --- | --- |
| `--check` | write nothing; list files that would change and exit with 1 |
| `--stdin` | format standard input to standard output |
| `--is-ignored <file>` | print nothing; exit 0 when the config's `ignore` list covers the file, 1 when not (2 on a config error); editors use it |
| `--config <file>` | use this `jacket.toml` instead of the nearest one |
| `-v`, `--verbose` | report every file, a summary, and lines longer than `max-width` |
| `--color auto\|always\|never` | colour in error messages (`NO_COLOR` is respected) |

Every flag also has a `--no-` form. Directories are searched for `*.jai` files.

The exit status is 0 on success, 1 when `--check` found files to change, and 2 on an error.

## Configuration

jaifmt reads the `[format]` section of the nearest `jacket.toml` above each file:

```toml
[format]
indent-width = 4
max-blank-lines = 2
brace-style = "same_line"   # or "preserve"
ignore = ["generated/**"]
```

A few more options add blank lines in specific places (between `case`s, before a `return`, ...). They are all off by default. [jaifmt](../docs/tools/jaifmt.md#settings) lists them. An unknown key is an error, so a typo can't go unnoticed.

## Building from source

Building jaifmt needs `jaic` with LLVM; `just build` does that ([building from source](../docs/building.md)). By hand:

```sh
jaic jaifmt/build.jai           # writes target/jaifmt
jaic jaifmt/build.jai - wasm    # writes target/jaifmt.wasm, used by the playground
```

The formatting itself lives in the `Extensions/Jai_Format` module, which works on strings and has no file access. This folder only holds the command-line program (`main.jai`), the build script (`build.jai`) and the two browser drivers (`playground.jai`, `wasm.jai`).

## More

- [jaifmt](../docs/tools/jaifmt.md) and the [format rules](../docs/tools/jaifmt-rules.md): running it, its settings and every rule
