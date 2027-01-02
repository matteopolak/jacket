# Doc comments

A comment directly above a declaration is its documentation, written in Markdown. The language server shows it in hover, completion and signature help, [`jacket doc`](jacket-doc.md) builds the API site from it, and in a library (a folder with `module.jai`) `jacket test` runs its examples. The compiler ignores comments.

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

Fields, enum members and parameters can also take a trailing comment, which counts only after a whole declaration with no `{`, so `f :: () { // note` does not document `f`. A parameter's doc is a comment above it or in the header, or else the item in the procedure's docs that starts with its name (`- name: text`). A constant that only renames another (`hello :: Impl.hello;`) and has no comment shows the target's docs.

### Links

Links are written as in rustdoc: `[print]`, ``[`print`]``, `[Basic.print]`, `[Point.x]`, `[Mode.IDLE]` or `[text](print)`. A link that resolves to nothing stays plain text, and `jailint`'s `broken_doc_link` reports it. `a[i]`, `[0]`, URLs and code are left alone.

A line that is exactly `@experimental`, above an item or in the comment opening `module.jai`, marks it experimental, and hover and the API site say so.

### Examples

A fenced block in a doc comment is a test. An untagged fence is Jai, and options follow the language:

| Fence | `jacket test` |
| --- | --- |
| ```` ```jai ```` | runs it, so `assert` what it shows |
| ```` ```jai,no_run ```` | only type-checks it, for windows, networks or files outside a temporary folder |
| ```` ```jai,ignore ```` | skips it |

`skip_on(wasm)`, `only(linux, macos)`, `needs(...)` and `timeout(...)` work as in [doc tests](jacket-test.md#doc-tests).

## Header comments in generated bindings

`Bindings_Generator` turns the comments in a C header into Markdown doc comments, unless `try_to_preserve_comments` is off. It reads Doxygen, kernel-doc, FreeType's, LZ4's and plain prose styles: parameter tags become `- name: text` items, returns become `Returns text`, tags such as `@note` and `@deprecated` become labelled paragraphs, code blocks become fences, and names the module declares become `[name]` links. License blocks, banners, separators and empty comments are dropped, and lines wrap at `[format] max-width`. A comment after a macro or enum value is kept as that item's docs.
