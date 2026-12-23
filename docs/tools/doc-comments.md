# Doc comments

A comment directly above a declaration is its documentation, written in Markdown. The language server shows it in hover, completion and signature help and resolves the `[name]` links in it, `jacket doc` builds the API site from it, and in a library (a root with `module.jai`) `jacket test` runs its examples. The compiler itself ignores comments.

```jai
// Multiplies `x` by `factor`.
//
// ```jai
// assert(scale(3, 4) == 12);
// ```
scale :: (x: int, factor: int) -> int {
    return x * factor;
}
```

In a library named `Scale`, `jacket test` reports that example as `doc: Scale.scale#1`.

## What counts

The docs are the run of `//` lines (`///` and `//!` work too) directly above the declaration, with no blank line between, or a `/* */` block ending directly above it. One space after the marker is dropped and the rest is Markdown. A line that is only `-----`, `=====` or four or more `/` ends the run.

Fields, enum members and parameters can also take a trailing comment, which counts only after a whole declaration with no `{`, so `f :: () { // note` doesn't document `f`. A parameter's doc is a comment above it or in the header, or failing that the item in the procedure's docs that starts with its name (`- name: text`). A constant that only renames another (`hello :: Impl.hello;`) and has no comment of its own shows the target's docs, so document the target.

Links are written as in rustdoc: `[print]`, ``[`print`]``, `[Basic.print]`, `[Point.x]`, `[Mode.IDLE]` or `[text](print)`. One that resolves to nothing stays plain text (`jailint`'s `broken_doc_link` reports it), and so do `a[i]`, `[0]`, URLs and code, which aren't reported. A line that is exactly `@experimental`, in the comment opening `module.jai` or above an item, marks it experimental. Hover says *Experimental* and `jaic -doc_model` reports `experimental: true`, so there's no need for a warning sentence.

### Examples

Fenced code in a doc comment is a test. An untagged fence is Jai, and options follow the language: ```` ```jai ```` runs, and should `assert` what it shows; ```` ```jai,no_run ```` is only type-checked, for things that need a window, the network or files outside a temporary folder; and ```` ```jai,ignore ```` is skipped. `skip_on(wasm)`, `only(linux, macos)`, `needs(...)` and `timeout(...)` work as they do in [`jacket test`](jacket-test.md).

## Header comments in generated bindings

`Bindings_Generator` turns the comments libclang finds in a C header into Markdown doc comments, unless you turn `try_to_preserve_comments` off. Visitors still see the raw text.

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

A name that the output binds (a function, type, enum or macro) becomes a `[name]` link, other than the name the comment is itself above, and anything else that looks like code (`NAME_*`, `foo()`) goes in backticks. Banners, separators, star columns, licence headers and empty comments are dropped. Backslash tags work like `@` ones, each starting a paragraph, and prose wraps at `[format].max_width` from the nearest `jacket.toml` above the working directory. A trailing `///<` stays on its member's line, since a doc below a field would belong to the next one, and indentation inside a trailing one-line comment isn't a code block. [Comments in the bound headers](bindings-comments.md) lists the styles that turn up.

Macros and enum values keep theirs too, from before them or after them on the line (`LZ4_MAX_INPUT_SIZE :: 0x7E000000; // 2 113 929 216 bytes`). A comment before an enum value belongs to that value only, although libclang also hands it to the ones after it that just commas separate. An enum keeps the header's blank lines between values, where a comment or preprocessor line doesn't count as blank.

The conversion is in `stdlib/internal/developer-tools/generator-comment-markdown.jai`, and `tools/developer_checks/check_developer_doc_comments.py` checks its exact output, the width and that `jacket doc` reads the parameter docs.

## Where references resolve

There's no setting for type references: `JAIC_STDLIB` and `-import_dir` choose the library roots `jaic -doc_model` searches. Markdown guides are published separately from the reference, through `[[doc.page]]` entries in `jacket.toml`.
