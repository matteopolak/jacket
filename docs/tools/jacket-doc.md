# jacket doc

`jacket doc` turns a Jai library into a static website, with a page for each module and item, a search box, your own Markdown pages and examples that run in the browser. The [standard library's site](https://jacket.matteopolak.com) is built with it. The [documenting chapter](../book/documenting.md) teaches how to write the comments; this page covers the site.

```sh
jacket doc                        # the project you are in
jacket doc path/to/my_lib         # a module (a folder with module.jai) or a folder of modules
jacket doc --module Basic         # only some modules, for a quick look
jacket doc --check                # build in memory and check links, writing nothing
jacket doc --stdlib               # the standard library
```

Outside a project, `jacket doc` documents the standard library. The site goes to `out/doc` in the [output folder](output-folder.md), and `--out` puts it elsewhere. Serve it with a server that resolves `/api/Basic` to `api/Basic.html`, such as `npx serve`; `python3 -m http.server` does not, and links are absolute, so opening the files from disk shows them unstyled. Every flag is in the [command-line reference](../reference/tools.md#documentation).

## What gets documented

Each folder with a `module.jai` is a module, except those named `internal` or `tests`. Its pages cover what its `module.jai` and the files of the folder it loads export, from both sides of an `#if`, so one site describes every system and marks where each item is available. A file nothing loads is left out. Declarations under `#scope_module` or `#scope_file` are left out too, except a type that a public signature names, which gets a page marked "Not exported".

The library can import its own modules and those on `[project] import-path`, and extra jaic flags go after `--`:

```sh
jacket doc lib -- -import_dir vendor
```

Keep to import folders there, since a `-os` or `-cpu` would conflict with the check the site makes for WebAssembly. Run `jacket dep sync` first if the library uses [dependencies](dependencies.md).

A public top-level `#insert` is compiled so that what it declares can be documented, in the compiler's sandbox and under its [compile-time limits](compile-time-limits.md). Those declarations need doc comments in the generated text, and an insert that cannot be expanded is a warning.

## Settings

Settings are the `[doc]` table of `jacket.toml`, with paths and patterns relative to that file. Flags win over them.

```toml
[doc]
path = "src/my_lib"                 # the library; default: this folder
name = "my_lib"                     # header and titles; default: the folder's name
breadcrumb = "my_lib"               # first crumb on every page; default: the folder's name
description = "API docs for my_lib."
home = "notes/home.md"              # the front page; default: name and description
logo = "assets/logo.svg"            # .svg or .png
icon = "assets/icon.svg"            # the tab icon, if not the logo
repo = "https://github.com/me/my_lib"    # turns on Source links
playground = "https://example.com/play"  # default: the site's own playground
since = "notes/since.tsv"           # "since X" labels, shown with --version
url = "https://docs.example.com"    # adds canonical links, sitemap.xml and robots.txt
og-image = "assets/social.png"      # preview image for shared links
site-name = "my_lib"
canonical-version = "1.4.0"         # other versions point here and are not indexed
theme = "doc-theme"                 # files that replace or extend the theme
files = ["install.sh"]              # copied to the site's root as they are
console-files = ["notes/screens.md"]     # not published, but their console blocks are checked
pages-title = "Guides"              # heading and folder of the [[doc.page]] pages

[[doc.category]]                    # sidebar headings, in order
name = "Library"
modules = ["src/my_lib/**"]

[[doc.category]]                    # a module goes under the last one that matches
name = "Experimental"
modules = ["src/my_lib/Labs/**"]
badge = "labs"                      # shown beside the module and its items
tip = "Not stable yet"              # the badge's hover text
color = "oklch(51% 0.1 70deg)"      # oklch(), #hex or a colour name
color-dark = "oklch(80% 0.11 75deg)"

[[doc.group]]                       # folding groups inside each heading
name = "Core"
modules = ["src/my_lib/Core", "src/my_lib/Util"]

[[doc.page]]                        # an extra page
file = "notes/guide.md"
name = "Guide"

[[doc.section]]                     # a long file split into pages
file = "notes/recipes.md"
name = "Recipes"

[doc.book]                          # chapters with their own sidebar
file = "docs/book/README.md"
name = "Learn"

[doc.spec]                          # the same, for a specification
file = "spec/README.md"
name = "Specification"

[doc.format]                        # jaifmt settings for examples in doc comments
blank-line-after-declarations = false
```

A module pattern that matches a folder matches the modules inside it. The build fails on a pattern that matches nothing, on a module that is in no group once you have groups, and on a badge colour with less than 4.5:1 contrast. A doc comment line that is exactly `@experimental` adds a badge to its item, or to a whole module from the comment at the top of `module.jai`.

Without `repo`, or for a file with uncommitted changes, there are no Source links. They point at the checkout's commit unless `--source-ref` names a tag or branch.

## Pages, books and the specification

### Front page and extra pages

`home` replaces the front page with a Markdown file, and each `[[doc.page]]` adds a page under `pages-title`. A link in them to a module's folder or `module.jai` goes to the module's page, so the same link works on GitHub and on the site. Raw HTML is shown as text, apart from `<kbd>`.

### Sections

A `[[doc.section]]` file becomes several pages. The text before its first `##` and the text under each `##` make an overview, each `##` is a group in the sidebar, and each `###` is a page of its own, on which deeper headings move up two levels. Links to its headings are rewritten to the page that holds them.

### Books

`[doc.book]` adds a header link, a contents page and chapters. In the contents file, the first link to a local `.md` file on each list line is a chapter, in order, and the `##` heading above it is its part. Chapters get previous and next links.

### Specification

`[doc.spec]` is made like a book, with its own header link. Its sidebar groups start folded, and a Jai block in it runs only when its fence says `editor`. Write a numbered reference as `[\[1\]](#ref-1)` in the text and `1. {#ref-1} [source](url)` in the list at the end of the page. The standard library's specification is generated from `docs/spec`, so run `python3 tools/spec/build.py --out target/spec` before documenting it.

## Code blocks in guides

### Editors

Every `jai` block in a book, and a ```` ```jai editor ```` block elsewhere, is a program the reader can edit and run. It has to be a whole program with a `main`. `jacket doc` runs each one while building and prints its output under it, so a page reads without JavaScript, and a block that fails stops the build with its file and line. The fence changes that:

| Fence | Effect |
| --- | --- |
| `jai fragment` | plain code, for part of a program |
| `jai compile_fail` | must not compile; the message is shown |
| `jai should_fail` | must fail when run |
| `jai no_run`, `jai ignore`, `jai skip_on(wasm)` | shown with Run disabled |

A browser has no files, threads or sockets, so code that needs them is `skip_on(wasm)`. To show what such a program prints, run it from a console block.

A block can show part of a file with ```` ```jai program=calc/memory.jai ````, relative to the chapter. Its lines must be consecutive lines that appear exactly once in the file, so the page cannot drift from the program. Run uses the whole file with the reader's changes, and the reader can reveal the lines around the excerpt. `jai fragment program=...` shows part of any file the same way without running it.

### Console blocks

A `console` block holds commands, each after `$ `, with the output of each. `jacket doc`, including with `--check`, runs them and fails when the output differs.

````text
```console cwd=../examples/slugs
$ jacket test
    Starting 4 tests
```
````

Only `jacket`, `jaic` and `cat` can be run, without a shell, so pipes, redirections and globs are errors. `cwd=` is relative to the guide's folder, and the commands must not change files that were already there. Times such as `12 ms` match any time, the result rows of `jacket test` match in any order, and trailing spaces are ignored. `--accept` writes what the commands printed into the guide.

### Comparisons and alerts

A `jai before` block followed by a `jai after` block is shown as one comparison, and words after `after` are named as its settings (`after indent-width=2`). A `jai example` block, optionally followed by a `diagnostic` block and a `jai fixed` block, becomes one card with the three parts captioned. GitHub's alerts (`> [!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]`, `[!CAUTION]`) work in pages and doc comments.

## Examples and link checks

A Jai fence in a doc comment is the same example `jacket test` runs, with the same [fence options](doc-comments.md#examples). On the site it gets an editor, a Run button and a link to the playground. Use a fence, since indented code is never run.

A build runs every example that has a Run button, compiled for WebAssembly as the page would run it, and fails if one fails or runs for more than 60 seconds without its own `timeout(...)`. Mark an example that cannot run in a browser `skip_on(wasm)`, or put that in the module's `// test:` header. Libraries from `jacket dep` and other foreign procedures cannot be called there. `--no-test-examples` skips the runs, and `--check` never runs examples, though it still runs editor and console blocks.

Every build also fails on a link that leads nowhere:

- A doc comment link such as `[Name]` or `[Module.item]` that names nothing. A bare name means one in the same module, so write `[Basic.print]` for another module's. `--allow-broken-links` makes this a warning.
- A link between pages that has no target.
- A public signature that mentions a type with no page. Document the type or re-export it.

## Module and item pages

A module page lists its parameters, then its declarations grouped by the file that declares them, with `#foreign` bindings marked "Foreign". Chips under the title say which systems the module builds for, which it works out from its `#assert OS == ...` lines, and an item carries its own when it is narrower.

An item page shows the signature and the [doc comment](doc-comments.md). Each overload of a procedure has its own card, types in signatures link to their pages, and a struct or enum is shown as declared with each field's doc above it. Search matches names, and a query with `->` matches signatures, such as `string -> [] string`.

"Since" labels come from the file `since` names, one row per item, and appear only with `--version`; an item without a row counts as new in that version.

## The playground

Every site has a [playground](playground.md) page, and its examples link to it. `[doc] playground` or `--playground-url` points the links somewhere else, and `--no-playground` builds a site without it, with the Run buttons disabled.

### The browser compiler

A release of jacket ships the compiler that the playground and Run buttons use, and `jacket doc` copies it into the site's `runtime/` folder, so nothing is downloaded, Node is not needed and the site loads it from no other host. If `jacket doc` reports the folder missing, reinstall jacket or pass `--no-playground`. `--runtime <dir>` uses a bundle you built instead, and then tests the examples under Node.

## Publishing

The site is static files, so any host works. Pass `--base-url /docs/` if it will not be at the root. GitHub Pages, Netlify and Cloudflare Pages serve the addresses as they are; another server has to try `<path>.html` for a path.

You may publish a site under any licence. The [licence exception](../license.md) covers the browser compiler and the other files `jacket doc` adds, as long as the compiler is unmodified and keeps its third-party notices. A site that carries a compiler you changed has to offer its source.

## Changing the theme

`[doc] theme = "folder"` or `--theme` names a folder whose files replace the built-in ones at the same paths, so overriding `assets/site.css` or `item.jai` is enough. `--emit-input <dir>` writes the data a template receives. A template that renders examples has to keep the `<div class="ed"><pre class="code">…</pre></div>` wrapper, which the editor attaches to.
