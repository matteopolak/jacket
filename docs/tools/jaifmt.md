# jaifmt (Jai formatter)

`jaifmt` formats Jai source. It is written in Jai. The output depends on the input's tokens, comments and blank lines, not on its spacing. Lines are never re-wrapped. If the output's token stream would differ from the input's, `jaifmt` refuses to write it, so formatting can't change what a program means.

## Formatting files

```sh
jacket fmt                                 # format the whole project
jacket fmt --check                         # CI: list files that would change, exit 1
jaic jaifmt/build.jai                      # build target/jaifmt (add `- wasm` for jaifmt.wasm)
target/jaifmt stdlib tests                 # rewrite in place
target/jaifmt --stdin < in.jai > out.jai   # editors
target/jaifmt --stdin --range 120:240 < in.jai > out.jai   # only the statements bytes 120..240 touch
```

`jacket fmt` runs `jaifmt` with the arguments as written.

Paths are files or directories. A directory is searched for `*.jai`, skipping dot-directories and symlinks. With no path, `jaifmt` formats the directory of the `jacket.toml` nearest to the working directory, or the working directory if there is none. Flags are declared at the top of `jaifmt/main.jai` and parsed by [`Extensions/Args`](../extensions/args.md).

For each file, `jaifmt`:

1. Finds the nearest `jacket.toml` (read once per directory).
2. Validates the complete file with [`Extensions/Toml`](../extensions/toml.md).
3. Reads the `[format]` and `[doc.format]` schemas.
4. Drops the file if an `ignore` pattern matches it.

`--no-config` skips the file. `--set KEY=VALUE` overrides one key.

Exit status:

| Status | Meaning |
| --- | --- |
| 0 | success |
| 1 | `--check` found files to change |
| 2 | an error: usage, an unreadable file, input that doesn't lex, or a failed token check |

`--check` lists `path:line` on standard output. When anything would change, it also prints a hint with the rules page (`RULES_URL` in `jaifmt/main.jai`) on standard error. `-v` links the `max-width` page next to long lines. Colour follows `NO_COLOR`, `FORCE_COLOR` and `CLICOLOR_FORCE`.

Files are formatted in parallel, one worker per logical core. `-j N` sets the worker count, and `-j 1` stays on one thread. Output, totals and exit status are the same for any `-j`, because the main thread reports results in sorted path order.

[Format rules](jaifmt-rules.md) shows every rule and setting with the code before and after.

## Settings

Settings are the `[format]` table of the nearest `jacket.toml` ([jacket](jacket.md)). `--config` overrides it.

```toml
[format]
indent-width = 4          # 1-16
case-indent = 4           # default indent_width
case-body-indent = 4      # default indent_width
max-blank-lines = 2
max-width = 100           # only reported by --verbose
brace-style = "same_line" # or "preserve"
blank-lines-between-items = true
blank-line-after-declarations = false   # plus blank_lines_around_blocks, blank_line_between_cases,
                                        # blank_line_before_comments, blank_line_after_guards, blank_line_before_return
format-doc-examples = true              # format the jai blocks in // comments
ignore = ["tests/corpus/**", "generated/*.jai"]   # globs relative to the file

# Overrides for the examples in doc comments only; any [format] key but ignore and
# format_doc_examples. A key left out is inherited from [format].
[doc.format]
blank-line-after-declarations = false
```

Ignore globs follow the same rules as lint paths ([jailint](jailint.md#configuring-lints)).

`jaifmt --is-ignored <file>` tells you whether a file is ignored. It exits 0 when ignored, 1 when not, and 2 on error. The VS Code and Neovim plugins use it.

### What the formatter changes

- **Lines.** Non-empty `{ ... }` bodies go on their own lines. `brace-style = "same_line"` joins a lone `{` to its header. `;`-separated statements are split. Kept as written: `.{ }` and `.[ ]` literals, braceless bodies, continued expressions and trailing comments.
- **Blank lines.** Trailing whitespace is removed, runs are capped at `max-blank-lines`, and the file ends with one newline. Blank lines are only added where a break already exists, and never removed. `blank-lines-between-items` (default on) separates file-level items. The `blank_line_*` options are opt-in.
- **Indentation** follows bracket nesting. Continuation lines keep their offset from the bracket or statement start.
- **Spacing** is none or one space, with no alignment. It follows the dominant style of `stdlib/`.
- **Left verbatim:** strings, here-strings, `#asm { }` bodies, and everything between `// jaifmt: off` and `// jaifmt: on`.
- **Doc examples.** With `format-doc-examples`, the `jai` blocks in `//` comment runs are formatted after the main pass and written back with the same prefix. `max-width` is reduced by the prefix width. A block is kept as written unless it formats, keeps its tokens and formats to itself. The file as a whole must keep its non-comment tokens, which catches fence-looking lines inside here-strings and block comments.
- **Doc example settings.** `[doc.format]` keys apply to those examples only. Unknown keys are dropped and warned about as `doc.format.<key>`.
- **Safety check.** The output is re-lexed and must have the same tokens, comments, and line breaks before the same tokens (the parser is line-sensitive in a few places). On a mismatch the file is left unchanged, the exit status is 2, and the message names the token.
- **Nesting limit.** Input with more than 1000 open brackets is refused before planning. The compiler refuses the same depth.

Layout-sensitive files: add them to `ignore` or wrap them in `// jaifmt: off` and `// jaifmt: on`.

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
  node --no-warnings tools/wasi_run.ts jaifmt.wasm --config-text $'[format]\nindent_width = 2' < in.jai
  ```

  It is much faster than the engine path but needs Memory64 (Chrome 133, Firefox 134, node 24, not Safari). Pages fall back to the engine otherwise. The wasm build formats one input from standard input and uses no threads.
- `node tools/browser/check_jaifmt_wasm.ts wasi jaifmt.wasm target/jaifmt` compares the wasm build with the native one.

## Requirements

`Jai_Format` uses `Basic` and `String` only. The CLI adds `File`, `File_Utilities`, `Sort` and `POSIX`/`Windows`. `jaifmt.wasm` needs a native `jaic` with `wasm-ld` and `Wasi_Runtime`.

`jaifmt/build.jai` builds optimized and needs a real `jaic`, not `-check`. CI, Nix and the tests use `jaic jaifmt/main.jai -O2`, which keeps the checks.

## Changing it

The module `stdlib/Extensions/Jai_Format/` holds:

- `lexer.jai`: the same token boundaries as `crates/jaic-syntax/src/lexer.rs`, but comments are tokens and each token records the whitespace before it.
- `format.jai`: `plan_lines` decides line breaks, then the emit loop writes each line with indentation from a stack of frames and zero or one space between tokens (`spacing_rule`).
- `config.jai`: `[format]` parsing and ignore globs, for standalone use and the browser. `Format_Config` carries `@toml(...)` notes (range, error message, skipped fields), and the file is read with [typed TOML decoding](../extensions/toml-typed.md). A new setting is one field with a note, plus a line in `move_setting` and `FORMAT_KEYS`.
- `project.jai`: the upward search for the governing `jacket.toml`.
- `range.jai`: `--range` and `format_range`. The file is lexed and cut into top-level statements, which end at a `;`, at a `}` that closes a body without `;`, `else` or a note after it, or at a `#scope_*` line. Statements the byte range overlaps are formatted as a text of their own and spliced back. Everything else is copied byte for byte. The region grows to take statements that share a line with it, and an empty range picks the statement it sits in. A range in no statement, or after a `// jaifmt: off`, changes nothing. Blank lines between the region and its neighbours are kept as written, and an error is reported against the region, not the file.

The command-line front end is `jaifmt/main.jai`. `format_batch` (`jaifmt/batch.jai`) reads, formats and writes each file independently. Config files are resolved before the workers start, because the config cache and its warnings are not thread-safe. `jaifmt/tests/batch-order.jai` checks that a parallel run gives the same results as a serial one.

Doc examples: `format_doc_examples_in` formats each block as a separate text (a file if the block declares `main`, else a procedure body that is unwrapped again). It checks tokens with `check_equivalent` and the whole file with `same_code_tokens`. `parse_config` checks each `[doc.format]` key like a `[format]` one and records it in `Format_Config.doc_format` (`key`, `value` as written). `doc_example_config` applies them in file order to a copy of the config. The file parser, `--set`, the browser formatter and the language server all go through `parse_config` and `format_apply_setting`. The safety check is `check_equivalent`, and the nesting limit is `nesting_limit_offset` and `MAX_NESTING` (`separate_statements` recurses once per block).

- **Spacing:** add to `spacing_rule` above the rules it overrides, plus a line in `stdlib/Extensions/Jai_Format/tests/fixtures/spacing.in.jai`.
- **A blank-line option:** change `statement_wants_blank`, add a field in `Format_Config`, an `apply_key` arm and a `FORMAT_KEYS` entry, the matching entry in `FORMAT_SETTINGS` and `Format` in `crates/jacket-config/src/schema.rs` (the sync test `jai_format_sync.rs` fails until they agree), and a `stmt-*` golden case.
- **Line structure:** `plan_lines`. Any break it adds or removes must be accepted by `break_change_allowed`, which may accept only breaks the parser ignores.
- **Indentation:** `line_indent`, `track`, `starts_statement`.
- **Lexer:** mirror `crates/jaic-syntax/src/lexer.rs` (`crates/jaic/tests/formatter_lexer.rs` fails on drift). If the parser starts depending on whitespace somewhere new, teach `check_equivalent`.
- **Rules page:** the ```` ```jai after ```` blocks in [Format rules](jaifmt-rules.md) are checked. The golden test (`Jai_Format/tests/golden.jai`) formats each ```` ```jai before ```` block with the settings named after `after` and fails if the output differs, so change the page when you change the output.
- **Golden tests:** `Jai_Format/tests/fixtures/<name>.in.jai` must format to `<name>.out.jai`. Run `jaic stdlib/Extensions/Jai_Format/tests/golden.jai -interp`. Regenerate with `-- --bless` and review the diff.
- **Glob matching:** `PathPattern` in `crates/jacket-config/src/pattern.rs` and `glob_path_match` in `Jai_Format/config.jai` both run `tests/glob/cases.txt`. CI runs `--check stdlib tests benchmarks tools jaifmt examples`.
- **Moving `jaifmt/`:** CI, `nix/jaifmt.nix`, `tools/browser/build_scripting_wasm.py`, `tools/dev/build_pgo.py`, the wasm check scripts and the jaic-cli tests name its files.
- **Keep the module free** of file access, threads and `#foreign` calls. The playground can't run them.
