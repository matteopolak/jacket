# Documenting a library

You may have noticed that the calculator library's declarations have comments above them, some with little programs inside. Those comments are all `jacket doc` needs to build a website for a library, with a page for each thing it exports and a search box.

## Doc comments

Any run of `//` lines directly above a declaration, with no blank line in between, documents it, and the text is Markdown. This is what `calculate` has:

```jai fragment program=../examples/calc-library/calc/module.jai
// Evaluates one line of arithmetic.
//
// ```jai
// width := Variable.{ "width", 12 };
// area, error := calculate("width * 2", .[width], .[]);
// assert(area == 24 && !error);
// ```
//
// - source: the line, such as `max($1, width) * 2`.
// - variables: the names the line can use, each a [Variable].
// - history: earlier results, which the line calls `$1`, `$2` and so on.
//
// Returns the value, or a message that points at the mistake. The message is
// allocated with the context's allocator.
calculate :: (source: string, variables: [] Variable, history: [] float64) -> value: float64, error: string {
```

The first sentence is used as the summary in lists and search results, so make it say what the thing does. After that, write what the signature can't tell a reader, such as when the call fails and who owns the memory that comes back.

A list item that begins with a parameter's name documents that parameter. Struct fields and enum members take a comment above them or at the end of their line. A name in square brackets, like `[Variable]` or `[Variable.name]`, becomes a link to that item's page, and `jacket lint` warns when a link doesn't resolve.

The comment at the very top of `module.jai` documents the module as a whole, and is the natural place for a first example.

## Examples are tests

The `jai` block above also runs under `jacket test`, as you saw in [Testing](testing.md#doc-tests). That matters more on a website than in the source, because a reader will copy it. An example that only prints something proves little, so end it with an `assert`.

On the built site each example also gets a Run button and an editor, with the compiler running in the reader's browser. There is nothing to install or configure for that.

## Building the site

From the library's folder:

```console cwd=../examples/calc-library/calc
$ jacket doc --check
❯ doc  check
  modules    1 · 4 items (1 procedures)
  examples   1 programs
✓ documented in 0.44 s
```

`--check` builds everything in memory and fails on a link that leads nowhere, or on a public signature that mentions a type with no page. It's worth running in CI. To write the site out:

```sh
jacket doc --out site
npx serve site
```

The second line serves it locally. Use a server like that one, which resolves `/api/calc` to `api/calc.html`; opening the files directly from disk loses the styles, because the links are absolute.

What the site contains is what the module exports. Declarations under `#scope_module`, such as the calculator's tokenizer and parser, don't appear, except for a type that a public signature names: it gets a page marked as not exported.

## Making it yours

The defaults come from the folder's name, and a `[doc]` table in `jacket.toml` overrides them. The calculator sets a description and the address the site will live at, which `jacket doc` asks for so that search engines can be pointed at the right copy:

```toml
[doc]
description = "Evaluates lines of arithmetic."
url = "https://calc.example.com"
```

`repo` turns on links to the source, and you can add Markdown pages of your own:

```toml
[[doc.page]]
file = "notes/syntax.md"
name = "Writing a line"
```

The pages are for what doesn't belong to any one declaration, such as a tutorial or, for the calculator, a description of what a line may contain. There are also settings for a logo, a front page, grouping many modules, and whole books like this one.

The site is static files, so any host will do, including GitHub Pages. Pass `--base-url` if it will live below the root. [jacket doc](../tools/jacket-doc.md) has all the settings, and [Doc comments](../tools/doc-comments.md) has the precise rules, which the editor's hover follows as well.
