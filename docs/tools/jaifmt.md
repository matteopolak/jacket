# jaifmt (Jai formatter)

`jaifmt` formats Jai source, and is itself written in Jai. What it prints depends on your tokens, comments and blank lines, not on how you spaced them. It never re-wraps a line, and you steer how a list is laid out with a trailing comma (see [Lists](#lists)). If the output wouldn't lex to the same tokens as the input, `jaifmt` refuses to write it, so formatting can't change what a program means.

## Formatting files

```sh
jacket fmt                                 # format the whole project
jacket fmt --check                         # CI: list files that would change, exit 1
jaic jaifmt/build.jai                      # build target/jaifmt (add `- wasm` for jaifmt.wasm)
target/jaifmt stdlib tests                 # rewrite in place
target/jaifmt --stdin < in.jai > out.jai   # editors
target/jaifmt --stdin --check < in.jai   # exit 1 when in.jai is not formatted
target/jaifmt --stdin --range 120:240 < in.jai > out.jai   # only the statements bytes 120..240 touch
```

`jacket fmt` runs `jaifmt` with your arguments as you wrote them.

Paths are files or directories. A directory is searched for `*.jai`, skipping dot-directories and symlinks. A file given more than once is formatted once. With no path, `jaifmt` formats the directory of the `jacket.toml` nearest to the working directory, or the working directory if there is none. Flags are declared at the top of `jaifmt/main.jai` and parsed by [`Extensions/Args`](../extensions/args.md).

For each file, `jaifmt`:

1. Finds the nearest `jacket.toml` (read once per directory).
2. Validates the complete file with [`Extensions/Toml`](../extensions/toml.md).
3. Reads the `[format]` and `[doc.format]` schemas.
4. Takes the keys that file leaves out from the workspace it is in and the files above it.
5. Drops the file if an `ignore` pattern matches it.

`--no-config` skips the file, and `-h` lists every flag. `--set KEY=VALUE` overrides one key.

Exit status:

| Status | Meaning |
| --- | --- |
| 0 | success |
| 1 | `--check` found files to change |
| 2 | an error: usage, an unreadable file, input that doesn't lex, or a failed token check |

`--check` lists `path:line` on standard output. When anything would change, it also prints a hint with the rules page (`RULES_URL` in `jaifmt/main.jai`) on standard error. `-v` links the `max-width` page next to long lines. Colour follows `NO_COLOR`, `FORCE_COLOR` and `CLICOLOR_FORCE`.

A file is replaced only once its new text is on disk in full, so an interrupted run or a full disk leaves the old one. Its permissions stay, and a symbolic link still leads to the same file.

Files are formatted in parallel, one worker per logical core. `-j N` sets the worker count, and `-j 1` stays on one thread. Output, totals and exit status are the same for any `-j`, because the main thread reports results in sorted path order.

## Lists

The comma after a list's last item picks its layout, as in `zig fmt`. This covers call arguments, parameter and return lists, and `.{ }`, `.[ ]` and `{ }` literals.

```jai
f(a, b,
  c,);        // one item per line, `)` on its own line
f(a,
  b, c);      // f(a, b, c);
```

- With the comma, each item gets its own line and the closing bracket goes on its own line. The items of an array literal without named items stay on the lines they were written on, so tables keep their rows.
- Without it, a list written over several lines is joined onto one line when the line fits `max-width`. If it doesn't fit, the list keeps its line breaks; `jaifmt` never wraps it.
- Every list follows its own comma, so nested lists can differ.
- A list holding a comment or a `{ }` body is never joined. Comments stay where they are.
- A list with a directive just before one of its commas (`#c_call,`) is not joined, since a comma there can be a directive's flag.

A comma after a return type separates the list's items or continues the return list, as the compiler reads it:

- A return list in parentheses, `-> (bool, string)`, ends at its `)` and is laid out as a list of its own.
- Otherwise, in an argument, parameter or literal list, the comma continues the return list only if the text up to the next `,` or closing bracket reaches a `{`. In `(cb: (int) -> int, x: int)` it separates parameters; in `.{ run = (x: int) -> bool, string { ... } }` it separates return values.
- Outside such a list, including inside a parenthesized return list, every such comma continues the return list.

A list is left as written when `jaifmt` can't read one of its return lists: code that doesn't parse, `ifx` in a return type, or a directive in one other than `#type`, `#run`, `#char`, `#this` or `#Context`.

[Format rules](jaifmt-rules.md) shows every rule and setting with the code before and after.

## Settings

Settings are the `[format]` and `[doc.format]` tables of the nearest `jacket.toml`, with the keys it leaves out taken from its [workspace](dependencies.md#workspaces)'s `[workspace.format]` and then from the files above it ([jacket](jacket.md#jackettoml)). `--config` overrides it.

```toml
[format]
indent-width = 4          # 1-16
case-indent = 4           # default indent-width
case-body-indent = 4      # default indent-width
max-blank-lines = 2
max-width = 100           # joined lists must fit; --verbose reports longer lines
brace-style = "same_line" # or "preserve"
blank-lines-between-items = true
blank-line-after-declarations = false   # plus blank-lines-around-blocks, blank-line-between-cases,
                                        # blank-line-before-comments, blank-line-after-guards, blank-line-before-return
format-doc-examples = true              # format the jai blocks in // comments
ignore = ["tests/corpus/**", "generated/*.jai"]   # globs relative to the file

# Overrides for the examples in doc comments only; any [format] key but ignore and
# format-doc-examples. A key left out is inherited from [format].
[doc.format]
blank-line-after-declarations = false
```

Ignore globs follow the same rules as lint paths ([jailint](jailint.md#configuring-lints)).

`jaifmt --is-ignored <file>` tells you whether a file is ignored. It exits 0 when ignored, 1 when not, and 2 on error. The VS Code and Neovim plugins use it.

### What the formatter changes

- **Lines.** Non-empty `{ ... }` bodies go on their own lines. `brace-style = "same_line"` joins a lone `{` to its header. `;`-separated statements are split. Lists follow their trailing comma (see [Lists](#lists)). Kept as written: braceless bodies, continued expressions and trailing comments.
- **Blank lines.** Trailing whitespace is removed, runs are capped at `max-blank-lines`, and the file ends with one newline. Blank lines are only added where a break already exists, and never removed. `blank-lines-between-items` (default on) separates file-level items. The `blank-line-*` options are opt-in.
- **Indentation** follows bracket nesting. Continuation lines keep their offset from the bracket or statement start.
- **Spacing** is none or one space, with no alignment. It follows the dominant style of `stdlib/`.
- **Left verbatim:** strings, here-strings, `#asm { }` bodies, and everything between `// jaifmt: off` and `// jaifmt: on`.
- **Doc examples.** With `format-doc-examples`, the `jai` blocks in `//` comment runs are formatted after the main pass and written back with the same prefix. `max-width` is reduced by the prefix width. A block is kept as written unless it formats, keeps its tokens and formats to itself. The file as a whole must keep its non-comment tokens, which catches fence-looking lines inside here-strings and block comments.
- **Doc example settings.** `[doc.format]` keys apply to those examples only. Unknown keys are dropped and warned about as `doc.format.<key>`.
- **Safety check.** The output is re-lexed and must have the same tokens, comments, and line breaks before the same tokens (the parser is line-sensitive in a few places). On a mismatch the file is left unchanged, the exit status is 2, and the message names the token.
- **Nesting limit.** Input with more than 1000 open brackets is refused before planning. The compiler refuses the same depth.

For a file whose layout matters, add it to `ignore` or wrap the part in `// jaifmt: off` and `// jaifmt: on`.

### TOML validation

Standalone and browser configuration parsing requires a complete valid TOML 1.1 document, including unrelated sections. Malformed statements, repeated keys and dotted-key or table redefinitions are line-specific errors. Unknown valid settings are ignored and warned about.

Settings consume decoded values, so integer spellings such as `indent-width = 0x2`, escaped strings and TOML 1.1 syntax work. `--set` converts values the same way. `[doc.format]` values keep their value spans and source order.

File discovery and ignore-glob matching stay in the formatter adapter. The Rust `jacket-config` parser is an independent implementation.

## Using the formatter as a module

The formatter is the extension module `Extensions/Jai_Format`. It takes text in and gives text out, with no file access, so the same code runs natively, under `jaic -interp` and in the browser.

```jai
#import "Extensions/Jai_Format";
config, config_error := parse_config(toml_text);
formatted, error := format_source(source, config);   // free `formatted`; on failure it is ""
```

`format_range(source, from, to, config)` formats only the statements a byte range touches. Errors are a `Format_Error` with a `kind` (`.NONE` on success), a message and, where the input has one, a line and column; `error_text` renders them. The module also has `find_config`, `is_ignored` (set `config.root` first), `tokens_equivalent` and `glob_match`. `Format_Config` fields mirror the TOML keys.

## Browser

- `jaifmt/playground.jai` runs in the wasm engine. `tools/browser/build_scripting_wasm.py` stages it in every browser bundle.
- `jaifmt/wasm.jai` is a WASI command. Build and run it like this:

  ```sh
  jaic jaifmt/wasm.jai -os wasm -O2 -no_debug_info -exe jaifmt.wasm
  node --no-warnings tools/wasi_run.ts jaifmt.wasm --config-text $'[format]\nindent-width = 2' < in.jai
  ```

  It is much faster than the engine path but needs Memory64 (Chrome 133, Firefox 134, node 24, not Safari). Pages fall back to the engine otherwise. The wasm build formats one input from standard input and uses no threads.
- `node tools/browser/check_jaifmt_wasm.ts wasi jaifmt.wasm target/jaifmt` compares the wasm build with the native one.

## Requirements

`Jai_Format` uses `Basic` and `String` only. The CLI adds `File`, `File_Utilities`, `Sort` and `POSIX`/`Windows`. `jaifmt.wasm` needs a native `jaic` with `wasm-ld` and `Wasi_Runtime`.

`jaifmt/build.jai` builds optimized and needs a real `jaic`, not `-check`. CI, Nix and the tests use `jaic jaifmt/main.jai -O2`, which keeps the checks.
