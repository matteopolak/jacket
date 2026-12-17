# Doc comments

Comments directly above a declaration are its documentation, written in Markdown. The language server shows them in hover, completion and signature help and resolves `[name]` links in them; `jacket doc` builds the API site from them and `jacket test` runs their examples. The compiler itself ignores comments.

## Convention

A declaration's docs are the run of `//` lines (`///` and `//!` work too) directly above it with no blank line, or a `/* */` block ending directly above it. One space after the marker is removed; the rest is Markdown. A line of only `-----`, `=====` or four or more `/` ends the run.

```jai
// Scales a [Point] by `factor`, starting from [`Mode.IDLE`].
//
// - factor: how much to grow
scale :: (p: Point, factor: int) -> Point { ... }

x: int; // trailing comments document fields, members and parameters
```

- Fields, enum members and parameters may have a trailing comment or lines above them. A trailing comment counts only after a whole declaration with no `{`, so `f :: () { // note` doesn't document `f`.
- A parameter's doc is a comment above it or in the header, else a list item in the procedure's docs starting with its name (`- name: text`).
- A line that is exactly `@experimental` marks a module (in the comment opening `module.jai`) or an item as experimental. `jaic -doc_model` strips it and reports `experimental: true`; hover shows *Experimental*. Use it instead of a warning sentence.
- Links are rustdoc-style: `[print]`, ``[`print`]``, `[Basic.print]`, `[Point.x]`, `[Mode.IDLE]`, `[text](print)`. An unresolved link stays plain text (jailint's `broken_doc_link` reports it), as do `a[i]`, `[0]`, URLs and code.
- A constant that only renames another (`hello :: Impl.hello;`) with no comment of its own shows the target's docs. Document the target only.

### Examples

Fenced code in a doc comment is a doc test that `jacket test` runs. Untagged fences render as `jai`. Options go after the language:

- ```` ```jai ```` runs and should `assert` its result.
- ```` ```jai,no_run ```` is only type-checked (windows, network, files outside a temp dir).
- ```` ```jai,ignore ```` is skipped.
- `skip_on(wasm)`, `only(linux, macos)`, `needs(...)` and `timeout(...)` work as in [jacket test](jacket-test.md).

## Header documentation in Bindings_Generator

With `try_to_preserve_comments` (the default), `Bindings_Generator` turns libclang header comments into Markdown doc comments; turning it off drops them. Visitors still see the raw text.

| Header | Output |
| --- | --- |
| `@brief text` | `text`, the first line |
| `@param[in] x text` | `- x: text` (`[out]` and `[in,out]` add "(output)" or "(input and output)") |
| `@return text`, `@retval v text` | `Returns text`, `- Returns `v`: text` |
| `@note`, `@warning`, `@deprecated`, `@since`, `@todo`, ... | a paragraph `**Note:** text`, ... |
| `@see`, `@sa`, `@copydoc` | `See also: [name], ...` |
| `@code` ... `@endcode`, `@verbatim` | a fence tagged `c`, the `{.lang}` given, or `text` |
| `@c x`, `@p x`, `\e x`, `\b x` | `` `x` ``, `*x*`, `**x**` |
| `Note :`, `name : text`, `@name:` | `**Note:**`, list items |
| other `@tag text` | kept as written, in a paragraph of its own |

A name the output binds (a function, type, enum or macro) becomes a link `[name]`, except the name of the declaration the comment is above; any other name made of code (`NAME_*`, `foo()`) is in backticks. Banners, separators, star columns, license headers and empty comments are dropped.

Backslash tags work too. Each tag starts its own paragraph. Prose wraps at `[format].max_width` from the nearest `jacket.toml` above the working directory. A trailing `///<` member doc stays on the member's line, since a doc below a field would document the next one. A trailing comment is one line of text: indentation inside it is not a code block. The styles found in the bound headers are in [bindings comments](bindings-comments.md).

Macros and enum values keep their comments too: the comment before a macro or value, or the one after it on its line (`LZ4_MAX_INPUT_SIZE :: 0x7E000000; // 2 113 929 216 bytes`). A comment before a value belongs to that value only, although libclang also hands it to the values after it that only commas separate from it. An enum keeps the blank lines of the header between its values; lines of a comment or of a preprocessor directive are not blank.

The conversion is in `stdlib/internal/developer-tools/generator-comment-markdown.jai`. `tools/developer_checks/check_developer_doc_comments.py` checks the exact output, the configured width, and that `jacket doc` reads the parameter docs.

## Search roots and settings

There is no separate type-reference setting. `JAIC_STDLIB` and `-import_dir` select the library search roots used by `jaic -doc_model`; `[[doc.page]]` entries in `jacket.toml` publish Markdown guides independently of declaration references.
