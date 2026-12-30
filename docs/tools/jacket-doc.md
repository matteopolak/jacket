# jacket doc

`jacket doc` turns a Jai library into a static website: a page per module and per item, a search index, and whatever Markdown pages your project lists. The standard library's own site is built this way, from the root `jacket.toml`.

Every doc-comment example gets a Run button that compiles and runs it in the browser, and the site has a playground page of its own. You don't set anything up for this (no Node, no wasm build, no download), because the release archive already holds the compiler ([the playground's files](#the-browser-compiler)). Nothing `jacket doc` makes is committed: a release builds the site, attaches `jacket-docs-<version>.tar.gz` and deploys it to https://jacket.matteopolak.com.

For how to write docs and examples, read the [documenting chapter](../book/documenting.md). This page is where you look up the tool and how the site is built.

```sh
jacket doc                                  # the project you are in, or the standard library outside one
jacket doc --stdlib                         # the standard library, from anywhere
jacket doc path/to/my_lib                   # a module (folder with module.jai) or a folder of modules
jacket doc --module String --module Basic   # just these, for a quick look
jacket doc --check                          # build in memory and check links only
```

Flags are in the [command-line reference](../reference/tools.md#documentation) and in [Command-line flags](#command-line-flags) below. `--no-playground` builds the site without the playground, and then the Run buttons are disabled and hovering one says why.

To look at the output you need a static server that finds `/api/Basic/print` in `api/Basic/print.html`. `python3 -m http.server` doesn't, and these do:

```sh
npx serve target/out/doc
python3 tools/dev/doc_serve.py        # in this repository
```

Links are absolute from `--base-url`, so opening the files straight from disk shows them unstyled.

## Settings: `[doc]` in `jacket.toml`

`jacket doc` with no path documents the project: the nearest `jacket.toml`, looking up from the current folder. `[doc] path` names the library inside it, and without one the library is the project's folder, so a module or a folder of modules must be there. Outside a project, and with `--stdlib`, it documents the bundled standard library with no settings. With a path, the nearest `jacket.toml` above it applies only if its `[doc]` is for that folder. Otherwise the site uses defaults. Paths and patterns are relative to the `jacket.toml`. Flags win over settings.

```toml
[doc]
path = "src/my_lib"                 # default: the jacket.toml's folder
name = "my_lib"                     # header and titles; default: the folder name
breadcrumb = "my_lib"               # first crumb on every page; default: the folder name
description = "API docs for my_lib."
home = "notes/home.md"              # the front page; default: the name and description
logo = "assets/logo.svg"            # .svg or .png for the header and tab; default: none
icon = "assets/icon.svg"            # tab icon when it should differ from the logo; default: logo
repo = "https://github.com/me/my_lib"   # Source links need it
playground = "https://example.com/play"  # default: the site's own playground page
since = "notes/since.tsv"           # "since X" labels; used only with --version
pages-title = "Guides"              # sidebar heading and folder of the [[doc.page]] pages
url = "https://docs.example.com"    # canonical origin: canonical links, og:url, sitemap.xml, robots.txt
og-image = "assets/social.png"      # a file (copied to assets/) or a URL; 1200x630 suits most sites
site-name = "my_lib"                # og:site_name; default: name
canonical-version = "1.4.0"         # other versions point their canonical here and get noindex
theme = "doc-theme"                 # files that replace or extend the built-in theme
files = ["install.sh"]              # published as they are at the site root (/install.sh); a name a page uses is an error
console-files = ["docs/assets/readme/screens.md"]   # not published; console blocks are run, `program=` blocks must still be in their program

# Sidebar and index headings, in order. A module goes under the last category that matches
# its folder; with none, modules are listed with no heading.
[[doc.category]]
name = "Library"
modules = ["src/my_lib/**"]

[[doc.category]]
name = "Experimental"
modules = ["src/my_lib/Labs/**"]
badge = "labs"                      # beside the module and its items; default: no badge
tip = "Not stable yet"              # hover text; default: the name
color = "oklch(51% 0.1 70.8deg)"      # oklch(), #hex or a colour name; default: muted
color-dark = "oklch(80% 0.11 75.4deg)" # default: color

# Folding groups inside each heading. With any, every module must be in one (last match wins).
[[doc.group]]
name = "Core"
modules = ["src/my_lib/Core", "src/my_lib/Util"]

# Extra pages, listed under `pages-title` in the sidebar. The header's link goes to the first.
[[doc.page]]
file = "notes/guide.md"
name = "Guide"

# A sidebar heading of its own, split from one file (see "Sections" below).
[[doc.section]]
file = "notes/recipes.md"
name = "Recipes"
```

`[doc.format]` is not a site setting. It holds `jaifmt` overrides for the examples in doc comments ([jaifmt-rules](jaifmt-rules.md#format-doc-examples)).

Rules for patterns and colours:

- A pattern that matches a module's folder also matches the modules inside it.
- `jacket doc` fails on a pattern that matches no module, on a module in no group (when there are groups), and on a colour that is not `#hex` or a plain name.
- `jacket doc` rejects a `[doc.category]` `color` or `color-dark` under 4.5:1 contrast and prints the ratio. It reads `oklch()` (out-of-gamut colours are clamped to sRGB), `#hex` and colour names.
- The header shows the version, repository button, playground link and pages link only when they are set.

The standard library's `[doc]` sits in the root `jacket.toml`. It has these parts:

- the categories "Standard library" (`stdlib/**`) and "Extensions" (`stdlib/Extensions/**`, with a teal "extension" badge)
- the topic groups
- the "Tools", "Lint rules" and "Format rules" sections, generated into `docs/reference/` and `docs/tools/jaifmt-rules.md`, and "C and C++ libraries" from `docs/tools/c-libraries.md`

Add new stdlib modules to a group there.

### Sections

A `[[doc.section]]` file is split at its headings:

- The text before the first `##`, plus each `##`'s own text and a list of its pages, is the overview at `<name as a slug>/`.
- Each `##` is a folding group in the sidebar.
- Each `###` is a page at `<section>/<heading slug>/`, titled with the heading. A `###` before any `##` goes in a group with no label.
- Inside a page, `####` and `#####` headings move up to `##` and `###`, so they reach its outline.
- A `##` with no `###` under it stays text on the overview. The Format rules' "Indentation" is one, so `format-rules#indentation` is still an anchor there.

The header link (`pages-title`) goes to the first `[[doc.page]]`, else to the overview of the section with that name. A link to `#heading` or `file.md#heading` of a split file goes to that heading's page.

### Home page

`[doc] home` sets a Markdown file that is rendered as the front page, with the module sidebar. Without it, the front page shows the name and description. The standard library's is `docs/reference/home.md`.

Links in the home file, and in every extra page, to a module's folder or `module.jai` go to that module's page. So `[Basic](../../stdlib/Basic)` works both on GitHub and on the site.

Raw HTML in any Markdown the site renders shows as text. The exception is a bare `<kbd>` and `</kbd>` for a key (`Press <kbd>/</kbd>`). One left open closes with its paragraph.

Configured pages and sections come first, followed by module categories, wherever the module sidebar is shown.

The implicit `#Context` reference is a configured Markdown section at `implicit-context`, linked from the home page. Directive identifiers such as `#Context` are not declaration names, so the doc model does not resolve them to a same-spelled user type.

### Books

`[doc.book]` makes a book of Markdown files: a header link (before the pages link), a contents page, and chapters, all under one folder. Nothing appears without it.

```toml
[doc.book]
file = "docs/book/README.md"   # the contents page, relative to jacket.toml
name = "Learn"                 # header link, sidebar heading and folder; default: Learn
```

The contents file lists the chapters:

- On each list line, the first link to a local `.md` file is a chapter, in order.
- The `##` heading above it is its part.
- A chapter's page is `<folder>/<file stem>` (`learn/procedures`). The contents page is `<folder>` (`learn`).

Book pages show the book's sidebar (Contents, then one open group per part) instead of the modules. Every other page keeps the module sidebar, which does not list the book. A chapter's `##` and `###` headings are its outline. Links between the book's files, and from other pages to them, go to their pages. A chapter listed twice, or also listed as a `[[doc.page]]` or `[[doc.section]]`, is an error. `console` blocks in the book run as in the other pages.

Each book page ends with plain text links (no box or background) to the page before and after it. They are labelled with those pages' titles and follow sidebar order: Contents, then the chapters as the contents file lists them. Contents has no previous link, and the last chapter has no next link. Other pages have none.

### Specification

`[doc.spec]` adds a second header link, after the book's, to the specification: a contents file and its pages, made like a book's and written under their own folder. It takes the same `file` and `name` (default `Specification`).

```toml
[doc.spec]
file = "target/spec/README.md"   # the contents page, relative to jacket.toml
name = "Specification"           # header link, sidebar heading and folder; default: Specification
```

The contents file lists the pages as a book's does: the first link to a local `.md` file on a list line is a page, and the `##` heading above it its part. The specification differs from a book in three ways:

- Its sidebar groups are folded, and only the group of the page shown is open, so the sidebar stays as short as the list of parts.
- A Jai block is an editor only when its fence says `editor`, so the fragments the specification shows are plain highlighted code and are never run.
- A repeated heading gets `-1`, `-2` after its anchor, as on GitHub, so every heading of a page has its own link.

A numbered reference is written `[\[1\]](#ref-1)` in the text and `1. {#ref-1} [source](url)` in the list at the page's end. `{#id}` at the start of an item is an anchor for `#id` links, and the site draws the number small and raised.

The repository's specification is `docs/spec`. Its contents page, indexes and links to the sources are made when the site is built, so run `python3 tools/spec/build.py --out target/spec` first (see `tools/spec/build.py`). `jacket doc` stops with that pointer when the contents file is missing.

### Breadcrumbs

Every page below the top of a section, a book or the specification shows its place above its title: the section, the part or group it is listed under, then the page, as `Specification › Basics › defer`. The section and the part link to the contents page and to the part's heading on it; the page itself is not a link. API pages start with the `breadcrumb` name and go on with the module path and the item. A contents page, an overview and the front page have none. The site builds the trail from the sidebar, so a guide never writes it.

### Special blocks in guides

**Before and after.** Two fences in a row, ```` ```jai before ```` then ```` ```jai after ````, render as one block split by a line ("Before", "After"). The block is stacked under 700px. Words after `after` are shown as the settings used: `indent-width=2` reads "After, with `indent-width = 2`".

**Example, finding and fix.** A ```` ```jai example ```` fence, optionally followed directly by a ```` ```diagnostic ```` fence and a ```` ```jai fixed ```` fence, renders as one card with a caption over each block ("Example", "Diagnostic", "Fixed"). `docs/reference/lint-rules.md` is written that way. In a diagnostic, `-` marks a removed line of a fix preview.

Code on these pages never scrolls sideways: a long line wraps, breaking at a space where it can. Jai fences are highlighted (see [Name colours](#name-colours)). Other fences are plain (usage lines, shell output).

### Name colours

Every Jai block on the site colours its names by what they are: types (`.t`), procedures and macros (`.f`), variables, parameters and constants (`.v`), fields (`.p`), enum members (`.e`) and modules (`.m`). Both themes define each colour in `site.css`. This covers doc-comment examples, book and guide blocks (editors, `fragment` blocks, `example`, `fixed`, `before` and `after` fences) and API declarations.

- **Checked blocks.** `jacket doc` type-checks each block's program and takes the class of every name the checker resolved. No code is generated or run, and blocks marked `no_run`, `ignore`, `skip_on(wasm)` or `compile_fail` are checked too. A block that does not compile keeps the names the checker got to.
- **Which program.** A doc-comment example is checked as `jacket test` builds it. An editor block is its program. Any other block is checked as `jacket test` checks an example without a `main`: its `#import` and `#load` lines first, the rest as the body of `main`, with `Basic` imported.
- **Speed.** Programs are checked 24 at a time, each as a module of one program, so the standard library is checked once per batch. A program the batch could not read is checked on its own. `--timings` reports this phase as `names`. `--check` skips it.
- **Language server.** An editor block that ran under `--runtime` (the bundle under Node) takes the language server's colours and inlay hints instead.
- **Declarations.** A struct, union or enum page colours a linked name by the kind of item it links to. Names declared directly in a struct or union body are fields, and in an enum body are members. Blocks the checker did not resolve get the same rules from the text around each name.
- **Playground.** With a compiler bundle the playground asks its language server for the names of each `.jai` file (about 400 ms after you stop typing) and colours them the same way. Until the answer comes, and for a program the checker cannot read, a name keeps its syntax colour: nothing is guessed. Lines you did not edit keep their colours meanwhile.
- **Not covered.** Source lines quoted in diagnostics and console output, library files opened read-only in the playground, and `.toml` and `.md` files are coloured from the text alone.

**Alerts.** GitHub's alert syntax (`> [!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]`, `[!CAUTION]`) in pages and doc comments renders as a block quote with the kind's title and colour.

### Console blocks

A ```` ```console ```` fence holds commands, each on a line starting with `$ `, and the lines each one prints. `jacket doc` (with `--check` too) runs them and fails when the output differs from the block, so a guide can't drift from the tools. `--no-test-examples` skips them.

````text
```console cwd=../examples/testing/slugs
$ jacket test
    Starting 4 tests
```
````

- **What runs.** `jacket` (this one), `jaic` and `cat`, without a shell. The folder of this `jacket` comes first on `PATH`, so a build program that runs `jacket test` runs the same one. Quotes group words, and `|`, `>`, `$` and globs are errors. Commands run in turn in `cwd=`, which is relative to the guide's folder (the guide's own folder without it). Stdout and stderr are merged in order, and colour is forced. `JAIC_PROGRESS=plain` is set, which gives the header, rows and verdict a terminal shows without the redrawn live line. `CI`, `NO_COLOR` and `COLUMNS` are unset. The commands run as on a UTF-8 terminal: `LC_ALL` and `LANG` are `en_US.UTF-8`, `TERM` is `xterm-256color` and `JAIC_DIAGNOSTICS=unicode`, since the pipe is not a terminal and the glyphs are chosen outright. Files the commands make are removed afterwards. Changing a file that was there is an error.
- **Comparing.** Line ends, trailing spaces and blank lines at the end are ignored. Times (`12 ms`, `0.21 s`) match any time. The result rows of `jacket test` match in any order, since tests run at once. A header keeps only its name, and a build's phase rows and `toolchain` row are not compared, since which of them show depends on how long each took. The diff names the guide's line.
- **Installed layout.** The commands run from a folder that holds `jacket`, `jaic` and `stdlib/` side by side, with no `JAIC_STDLIB`, so a capture is what a user of an installed jacket sees. A command that prints a `toolchain` row for a checkout's library or a development build is an error.
- **Colours.** The Markdown holds plain text. What the commands printed, escapes and all, is kept beside the guide in `<guide>.console.json`. The site renders its SGR colours (bold, dim, the 16 colours) as `ansi-*` spans under a "Terminal" caption. A block whose capture is missing or stale is an error and renders as plain text. A capture is stale when its text or its colours differ from what the commands print now. Colours never come from guessing.
- **Failures and warnings.** A guide shows what works, so a command that exits with a non-zero status, ends in a `failed` verdict or prints an `error:` line is an error, and so is output with a `warning` diagnostic. A block that shows one on purpose says so: ```` ```console cwd=... fails ```` for a failing command, `warns` for a warning (both can be given). A block that says `fails` or `warns` must show one, so the word cannot outlive the failure. A `cache` block is not run again, so its text is held to the same rule. Mark a block only when the text around it explains the failure or warning.
- **`cache`.** A ```` ```console cwd=... cache ```` block is run only when its capture is missing or no longer matches its text, so `jacket doc` keeps what it printed once. Use it for output that depends on the machine: timings, installed cross tools, the toolchain cache. To run one again, edit its text or delete its capture.
- **`seed=FROM:TO`.** A block can have files placed in its folder before its commands run, and removed after: `FROM` is a file relative to the guide's folder, `TO` a path relative to `cwd=`, and folders on the way are made. Use it for a file several blocks need, such as a bench baseline, so it is committed once. A target that already exists is an error. A block can have several.
- **Versions.** A `jaic X.Y.Z` in a block is compared as the same whatever the number. Pages and images show the version of the `jacket` that builds them, and `jacket doc --check` reports a guide or image that shows another one. `--accept` updates them without running a command, so a release needs no cross tools.
- **`jacket doc --accept`** writes what the commands printed into the guides and the captures. A block whose text still matches, apart from times, is left alone.
- **`svg=NAME`.** Also writes the block's capture as `NAME.svg` beside the guide, for pages that can't show the site's colours, such as the README.
  - The text stays text, and the 16 colours follow the terminal palette.
  - A `prefers-color-scheme` rule switches between a light and a dark palette. Each colour is at least 4.5:1 against its background, checked by a unit test.
  - The image paints its own background, so it reads on a page of either scheme.
  - A missing or stale image is an error. `jacket doc --accept` writes it.
  - Blocks that are not in a published guide go in a file listed in `[doc] console-files`. `docs/assets/readme/screens.md` is the README's, and the folders it runs in are `docs/examples/readme/`. A file listed there also has its `program=` blocks checked, as a published page does.
- **`world=FOLDER`.** Runs the block against offline git hosts, for `jacket dep`.
  - `FOLDER` is relative to the guide's folder. It holds `<host>/<owner>/<name>/`, each with a `releases` file and a folder per tag with the files at that release. The `releases` file has one `tag age` line per release, oldest first (`v1.3.0 20h`).
  - The block runs in a copy of its `cwd=` folder that is a fresh git repository, so `jacket dep add` changes only the copy.
  - `https://<host>/<owner>/<name>` is fetched from a local repository with one commit and tag per release. Authors and dates are fixed, so the commit ids never change.
  - The release list is served on localhost. Each release is published its age before the run, so "published 20 hours ago" holds on any day.
  - `GITHUB_TOKEN` and `GITLAB_TOKEN` are unset, and the release-time cache is private to the block.
  - `docs/examples/dependencies/` is a world and a project.
- **Example projects.** The folders that the guides and the book run in live in `docs/examples/<page>/`. Set `[test] jobs = 1` in their `jacket.toml` so tests print in a fixed order.

### Editor blocks

On a book page, every ```` ```jai ```` fence is an editor block. On other pages, a fence opts in with ```` ```jai editor ````. Other fence words:

- ```` ```jai fragment ```` keeps a block as plain code: part of a program, or a file of a project.
- `jai example`, `jai fixed`, `jai before` and `jai after` keep their own meaning.

An editor block is a whole program with a `main`. It runs as written, with nothing added. It shows the code with the floating tools, and an output pane under the code.

**Line numbers.** Every code block of more than one line shows line numbers, except shell sessions, console output, diagnostics and plain text. Editor blocks number their lines beside the code, and the numbers follow the text as it is edited, and the gutter is hidden while the code is one line. A block that cannot run (a build with `--no-playground`, or a skipped fence) is numbered like the blocks below. Other blocks (Learn pages, the language reference, tools pages and API examples) have one `<span class="ln">` per line, and `site.css` draws each number as generated content in the span's padding. A wrapped line keeps its number on its first row, and selecting or copying never includes the numbers. They need no JavaScript. `example::numbered` decides which blocks are numbered.

**Language server in the page.** An editor block shows these as soon as the page loads, with no server running: line numbers, the error underlines and gutter icons that the playground draws, the server's colours for names, its inlay hints and its hover text.

- `jacket doc --runtime` collects them while it runs each block, by asking `engine.lsp`. What ships equals what the live server says about the unedited text.
- A block with diagnostics carries them in `data-marks` on its `figure.ex` as `[line, char, endLine, endChar, severity, message]` tuples. Blocks with none carry nothing.
- Names are coloured in the HTML by their semantic token type. Without `--runtime` the type checker colours them ([Name colours](#name-colours)).
- Hints are empty `<span class="ih" data-ih="label">` elements, drawn by CSS. They stay while the editor has focus. The textarea has no hints, so the editor draws the selection from the code and places a click into code with hints itself.
- Hover text goes into the block's `examples/<id>.json` as `hovers: {texts, at: [line, char, length, text index]}`.
- Hovers on the unedited text read the shipped data and start no server.
- The server (`engine.lsp` in the compiler worker) starts only when the reader edits a block or rests the pointer on a name in it. Its messages then replace the shipped ones. Editing back to the built text restores them. An edit keeps the colours and hints of the lines it leaves alone and drops those of the lines it touches until the server answers for the new text. Then it recolours the edited names and draws its hints again.
- All blocks of a page share one session and the file `main.jai`.
- Hover shows the block's messages at once and the server's types when they arrive.
- The popover, here and in the playground, fades in and out over 140 ms (at once under `prefers-reduced-motion`). It closes 200 ms after the pointer leaves its name, unless the pointer moves onto it. It never waits for the server to close. It stays inside the viewport and, in the playground, inside the editor: it opens above the pointer if it fits, else below, else on the roomier side with its height cut so it scrolls.
- Without `--runtime` (interpreter) and on library sites (`modules`), blocks have no marks and no live server. API doc-comment examples have neither numbers nor server.

**Parts of a program.** On a book page, ```` ```jai program=calculator/memory.jai ```` makes a block a range of that file, relative to the chapter.

- The block's lines must be consecutive lines of the file that appear there once. Otherwise the build stops with the block's file and line.
- The page holds the whole program, one `.ln` span per line with the others `hidden`. The gutter numbers the program's lines.
- The "N more above" and "N more below" bars show 20 more lines at a time. An edit is kept, with the new lines around it.
- Run, the build-time run, the language server and the playground link all use the whole program, with the shown lines replaced by the editor's text.
- Blocks that show parts of one file run it once while building.
- `jai fragment program=NAME` shows lines of any file the same way, for code that is not a program with a `main` (a build program, a module, a test file). The block is not run and has no editor. Its lines must be consecutive lines of the file that appear there once, or the build stops with the block's file and line, so the page cannot drift from the example its captures run. The page shows the file's path under `examples/`, without the chapter's folder, above the code.
- A block does not name its file in a first line comment (`// calc/build.jai`). That is an error; use `program=`.
- `docs/book/calculator/<chapter>.jai` holds the calculator as each chapter leaves it. `<chapter>-<n>.jai` holds a version from partway through, and `fails/<chapter>.jai` a version that a `compile_fail` block shows, which the linter skips.

**Run while building.** `jacket doc` runs every editor block before it renders, with the engine that tests examples (`--runtime`: the bundle under Node; otherwise `jaic -interp -os wasm`, which needs no Node). It writes what the block printed into the pane: the text, or a muted "No output".

- A status icon in the pane's corner is a check (tooltip "Ran"), or a red cross and a red edge for a failure ("Failed").
- Compiler messages are coloured as diagnostics, and the numbered source lines in them as Jai code.
- The page shows the output without JavaScript and without the bundle.
- A block that fails stops the build with its file and line, unless its fence marks it. `compile_fail` means the output is the compiler's message, coloured as a diagnostic. `should_fail` means a failure at run time.
- A block marked to fail that runs is an error too.
- A block without a `main` is an error that asks for `fragment`.

**Not run.** `skip_on(wasm)` (code the browser can't run: files, threads, sockets), `no_run` and `ignore` show the block with a disabled Run button that says why, and no pane. To show such a program's output, use a `console` block that runs it from `docs/examples/`. `--check` runs the editor blocks and fails as a build does. `--no-test-examples` runs nothing, and the panes wait for Run.

**In the page.**

- The editor is made when the pointer comes over the code, on a touch, or when the code gets focus. It is a focusable block labelled "Example code, editable". The compiler loads on the first Run.
- Run, or <kbd>Ctrl</kbd>+<kbd>Enter</kbd> in the editor, replaces the pane with the reader's own run. The old output stays, dimmed, with a spinner in the corner while it compiles. The pane then eases to its new height (at once under `prefers-reduced-motion`).
- Workspace files in a message are named relative to the workspace (`main.jai:4:18`).
- With `--no-playground`, Run is disabled and the panes keep the build's output.
- The pane is a `role="status"` region.

## Doc-comment examples

A ```` ```jai ```` fence in a doc comment is read the way `jacket test` reads it. So `ignore`, `no_run` and `skip_on(wasm)` mean the same in both.

- The Run button fetches `examples/<id>.json` and runs the program in a worker with a step budget.
- "Open in playground" goes to `<playground>#code=<base64url of the program>`.
- Examples with a Run button are editable. A transparent textarea lies over the highlighted code, and the page recolours the text as you type. Run, Copy and the playground link use the edited text.
- The tools float in the block's top-right corner: Reset, Copy and the playground link as icons, and a Run button. They are dimmed until the block is hovered or focused, and always full on touch screens. Each has a label for screen readers and a tooltip. Copy turns into a check for a moment.
- The code is padded so the tools never cover it. On a screen under 600px they sit above the first line.
- The editor draws its own 2px caret and tints the caret's line as the playground does. A press that starts before the textarea exists, such as a tap, still puts the caret where it landed.
- A bracket (`()`, `[]` or `{}`) just before the caret, else just after it, is boxed with the bracket it pairs with, in the editors and the playground. Brackets in strings, here-strings and comments don't count, and a bracket with no partner gets no box. `brackets.mjs` finds the pair, `jacketCaret` draws the boxes, and the `--bracket` colour sets them for each theme.
- Without JavaScript the code is a plain highlighted block.
- **Indented code** in a doc comment is a plain code block and is never run. `jacket doc` warns for each. Use ```` ```jai ````. Use `jai,ignore` for fragments, and `jai,no_run` for complete programs that need a file or network.

### Testing examples

A build runs every example that has a Run button and fails if one fails.

- Each runs as the exact program the page sends, for the `wasm` target, with the `// test:` header of the module's `module.jai` applied as `jacket test` does.
- Each is stopped at its own `timeout(n)`, or after 60 s without one.
- By default and with `--no-playground`, examples run in `jaic -interp -os wasm`, three at a time.
- With `--runtime`, they run in the bundle's own `engine.mjs` under Node, which is what the browser loads. `--runtime` is an error when `node` is not on `PATH` and when the library has extra import folders. Only a `--runtime` bundle you built yourself uses Node.
- Neither engine is picked by what happens to be installed.
- For a library other than the standard library, the library's own `.jai` files go to the compiler below `modules/` beside each example, both in the test and in the site (`runtime/modules.json`).
- Mark an example that can't run in a browser (threads, sockets, files, native libraries) `skip_on(wasm)` or `skip_on(.WASM, reason = "...")`. A whole module goes in its `// test:` header.
- `--no-test-examples` skips this. `--check` never runs examples.

### Link checks

`--check` (and every build) fails on:

- **A broken doc-comment link.** A link written like an intra-doc link (`[Name]`, `[Module.item]`, `` [`name`] ``) that names no item of the library or of another module. It is printed as `file:line: [Name] names nothing`. Prose such as `[x]`, `[TODO]` and a plain lowercase word is left alone.
  - A bare name resolves only within the module, from the same files that `jailint`'s `broken_doc_link` and the editor's hover see. Link another module's item as `[Basic.print]`.
  - The exception is a name that a module imported by the module's files declares, such as an extension naming the base module's procedures through the shared `internal/` module. It links to the page of the module that publishes it.
  - `--allow-broken-links` turns these failures into warnings.
- **Bad internal links.** Links ending in `.html` or `/`, links to files that weren't written, and an item and module of the same name.
- **A type with no page.** A type in a signature, field or type value that has no page to link to. These are exempt: language builtins and prelude names, polymorphic and module parameters, and private declarations with no documented re-export. There is no allow list. Fix a failure by documenting or re-exporting the type. A type declared in a module that is not part of the site (`Json_Value` in `Extensions/Gltf` documented alone) can't have a page and is not counted. It shows as plain text.
- **A generated item with no doc comment.** See [Top-level `#insert`](#top-level-insert).

## What the pages show

### Output files and URLs

Pages are linked without a trailing slash. `/api/Basic/print` is the file `api/Basic/print.html`, and the front page is `/` (`index.html`). GitHub Pages, Netlify and Cloudflare Pages look a path up as `<path>.html`. A server that doesn't needs that rule. An old link with a trailing slash lands on `404.html`, which `site.js` sends to the slashless address.

A module and its items share a name (`api/Tls.html`, `api/Tls/Thing.html`). Characters that can't be in a file name become `-` plus a hex code (`operator-3c`). Names that differ only in case (`Head`, `head`) would share a file on macOS and Windows. So the lowercase one keeps its name, and the others add their kind (`Head-struct`). The search index carries such a name as an extra column.

| Path | What |
| --- | --- |
| `index.html` | the front page: the `[doc] home` file, else the name and description |
| `api/<Module>.html`, `api/<Module>/<name>.html` | a module; an item |
| `<pages_title>/<page>.html` | the `[[doc.page]]` pages |
| `<section>.html`, `<section>/<heading>.html` | a `[[doc.section]]`: its overview and one page per `###` |
| `<book>.html`, `<book>/<chapter>.html` | the `[doc.book]`: its contents page and chapters |
| `<spec>.html`, `<spec>/<page>.html` | the `[doc.spec]`: its contents page and pages |
| `examples/<id>.json` | the parts of each example's program, for Run and the playground link |
| `runtime/`, `runtime.json` | the browser compiler and where pages look for it |
| `assets/` | `site.css`, `site.js`, `run-worker.js`, `icons.svg` (the icon sprite), `categories.css`, `favicon.svg`, the logo, the social image. Pages link the CSS, scripts and sprite with `?v=<content hash>`, so they can be cached for a long time |
| `404.html` | search and the module list; links are absolute from `--base-url`, so it works at any depth |
| `sitemap.xml`, `robots.txt` | with `[doc] url` only; past 50,000 URLs or 50 MB, `sitemap.xml` is an index of `sitemap-1.xml`, … |

### Which modules are documented

- Modules are the folders of the library that have a `module.jai`, minus `internal/` and `tests/`.
- A module's own files are its `module.jai` and the files of its folder that it reaches through `#load` and `#import,file`, in either branch of an `#if`, as the compiler reads it.
- They also include files reached through a standard library `internal/` module that it re-exports (`using Api :: #import "internal/api"`), whose `#load`s of files in the folder count. The facade modules `Windows`, `POSIX`, `Objective_C` and `Curl` work this way.
- A file that nothing loads is not documented, and its names are not in scope for links.
- `prelude/` is a module page too. Every program imports it, so the page says so instead of showing an `#import` line.
- When the path is itself a module, its id is the folder name, and the modules inside it are `name/sub`.

The library's own folder is passed to `jaic` as `-import_dir`, so its modules can import each other. The nearest `jacket.toml`'s `[project] import-path` follows, as for `jacket build` and `jacket test`. Then come any flags after `--`:

```sh
jacket doc lib -- -import_dir vendor
```

The libraries jacket builds are found as `jacket build` finds them: run `jacket dep sync` first. Examples run as they would in the browser, where such a library's procedures cannot be called: mark an example that calls one `skip_on(wasm)`. A top-level `#insert` can use the library's constants and types, but compile-time code cannot call its procedures. The same holds for any foreign procedure: the build runs no foreign code, and the page of an `#insert` that calls one says so.

Relative paths are read from the current folder. Every `jaic` run of the build takes these flags: the model, the wasm check and the interpreter that tests examples. Put only import folders there. A `-os` or `-cpu` would fight the wasm check. The model finds imports through those folders and then the standard library, so a type from another module of the library links to its page.

### Module pages

- **Module parameters.** Each `#module_parameters` of the module's files becomes a "Module parameters" section before the items. It shows name, type, default, and the doc comment above or after the parameter. Put one parameter per line so each has its own comment. Names in the type and default link to what they resolve to. `jaic -doc_gaps` lists the module's own, not those of a module it re-exports. Declarations in a `#module_parameters` body (an enum a parameter's type needs) are ordinary items, and `#scope_file` or `#scope_module` inside the body hides them as at the top level.
- **Native bindings.** A file that exports a top-level `#foreign` procedure mirrors a native API.
  - Files under `internal/` don't count. `#intrinsic` or `#compiler` procedures never make a file a binding. Private native helpers under `#scope_file` or `#scope_module` don't mark the API as foreign. A procedure with a body in such a file is not a binding.
  - The module page lists a binding file's declarations in the usual sections after the module's own items, with a "Foreign" badge, and each gets an item page.
  - Search ranks bindings below the library's own API, and their `since` label is left off.
  - `jaic -doc_gaps` uses a broader rule: it skips every file that exports a bodiless top-level procedure, including an exported intrinsic. Private bodiless helpers don't count.
- **Rows.** A struct, union or enum row shows its fields or members inline. A row taller than 200px folds with "Show more", and opening is one-way until reload. A constant that instantiates one of the module's own structs (`u8x16 :: Vector(u8, 16)`) is listed as a type.
- **Grouping.** Module pages group by declaring file (`bytes.jai` is "Bytes"). When procedures are split into groups, foreign bindings get one "Foreign" group instead of their file's, so each item is listed once.
- **"On this page" rail.** It opens every list with a section on screen, marks the items on screen with a guide line, and folds the rest as you scroll. A list the reader opens stays open. Without JavaScript every list is open.
- **Platforms.** A module page lists every system under its title as a chip:
  - Green when everything works there.
  - Amber when some items aren't available. The tip says how many.
  - Red when the module doesn't build there.

  A module is available on the systems it asserts (`#assert OS == ...`), else macOS, Linux and Windows, plus Wasm when it builds for `-os wasm`. Android and iOS are listed only for modules that name them. An item row gets a small red chip for each system its module runs on but it does not. An item page lists the same systems as its module page, green or red for that item alone.

### Item pages

- What a page says comes from the doc comment ([doc comments](doc-comments.md)).
- The signature (or a constant's value) comes first, then the description.
- **Procedures.** A procedure card is its signature, description and examples. There are no Parameters or Returns sections. Docs for a parameter or result are listed under the signature, only for those with text. Document parameters with `- name: text` or a comment on the parameter.
  - A procedure's doc comment belongs to its overload, so the item's own `docs` are empty in the model. Only an alias (`twice :: scale;`) keeps a comment of its own, shown as the page's lead.
  - Declarations of one signature in the branches of an `#if`, or in files loaded for different systems, are one procedure limited to the systems of them all. Only different signatures or docs stay as separate cards.
  - A lone overload's first paragraph is the page's summary, and its card keeps the rest. With several overloads, each is a card headed "Overload N", and the summary repeats the first one's lead.
  - Module rows and search results list every overload's signature.
- **Linked types.** Signatures, fields and the values of type aliases and constants link each type to its page. A name is resolved through every alias hop in order, and the nearest one with a page is linked. So `background: Color` goes to `Color`, not to the `Vector4` it aliases. Resolution follows `using` imports, loaded files and module parameters, and ignores names inside strings. A constant whose value is a type (including a procedure type) is kind "type". Its page shows the alias as written rather than the target's fields.
- **One name, several definitions.** A struct, enum, type or constant defined in more than one branch of an `#if` keeps every definition that differs from the first. `File_Watcher` is one struct on macOS and another elsewhere. Branches that say the same stay one definition. The item page shows each under its systems, a module row lists each, and search covers them all.
- **Declarations.** A struct, union or enum page opens with its declaration as written, without the comments that are a field's docs.
  - Each field's doc is written above its line as `// ...` comments. The line has `id="m-<name>"`, so `#m-<field>` links highlight it.
  - A doc of more than one paragraph or with a code block shows its first sentence there and keeps a Fields (Members) table row with the full text.
  - A field with no line (a name in a nested struct) keeps a table row if it has docs.
  - Both branches of an `#if` in a struct list their fields.
  - The condition and the operand of a value directive (`#run`, `#place`, `#code`, `#insert`, `#location`, `#bake_arguments`) are never type references.
  - A `[Type.field]` link goes to the field's line or row, else to `#declaration`.
- **Private types.** A `#scope_module` or `#scope_file` struct, union or enum that a public item names, directly or through other private types' fields, gets a page marked "Not exported" with `noindex`, so links to it work. It is left out of the module page, sidebar, search and sitemap. A private type whose name clashes with a public item is skipped.
- **Module names.** A module has three:
  - `id` is its page's place below the documented folder. It is `Json` when only `stdlib/Extensions/Json` is documented.
  - `doc_key` is what the compiler's `jaidoc:` links call it.
  - `import-path` is what an example imports.

  Links resolve through `doc_key`. Examples and the import line use `import-path`. Two modules with one `doc_key` leave their links unresolved rather than guessing.
- **Source links** need `repo`. They go to the commit that `jacket doc` was built from when the library is in a git checkout. A file with uncommitted changes gets none. `--source-ref` overrides. Outside a checkout, or when `git` fails, and without `--source-ref`, there are no Source links and `jacket doc` warns. Guides get the same warning, because their links that leave the config folder resolve from the checkout's top.
- **"Since" labels.** Labels such as `since 0.24.0` come from the file `[doc] since` names, and only when `--version` is given. The standard library's is `crates/jacket/src/doc/since.tsv`. An item with no row is new in the version being built. After a release is tagged, run `tools/generators/generate_doc_since.py` and commit the file. It adds only new tags, and `--full` rereads all. `check_generated.py` only validates the file.
- **Versions menu.** `versions.json` lists one version. A site that hosts several replaces it with one entry each.

### Badges

- A doc comment line that is exactly `@experimental` adds an amber badge. Every item of an experimental module inherits it.
- A category with a `badge` puts it on its modules and items. It is coloured by `assets/categories.css`.
- Sidebars and search show badges as coloured dots.

### Top-level `#insert`

A module with a public top-level `#insert` (not under `#scope_file` or `#scope_module`) is compiled once, as `#import "Module";` with default module parameters. `jaic -doc_model` takes the full text each insert produced and parses it like a file the module loads. Its declarations are items, with docs from their own comments. A module with no such insert is never compiled. Compile-time code runs in the compiler's sandbox with the usual step limit.

- **Generated items.** The model names the text `<file>#insert:<line>`. Each declaration is marked `"generated": true`, and its Source link goes to the `#insert`. Pages tag it "generated".
- **Failures.** An insert that can't be expanded (a compile error, module parameters without a default) is a warning with its file, line and the compiler's message. What it declares is missing from the pages. An insert that expands to nothing, or sits in an `#if` branch that is off, is silent. An `#insert` inside generated text is followed to 32 levels. Past that, as when an insert inserts itself, it is a warning. A nested insert's declarations link to the outermost `#insert`.
- **Docs.** A generated item with no doc comment fails the build and names the `#insert` that made it. The comment has to be in the text the generator emits.

### Page metadata

Every page gets:

- a title made from `[doc] name` (`String.trim — Jacket`, `String — Jacket`; the index is the name alone)
- a description from the summary (plain text, at most 155 characters)
- `lang`, `theme-color` for both schemes, a favicon, and Open Graph and Twitter tags
- `TechArticle` JSON-LD on item pages, and a `BreadcrumbList` on pages with a breadcrumb

Without `[doc] url` there is no canonical, `og:url`, sitemap or `robots.txt`, and `jacket doc` warns once. A page with an empty description gets no description tags. `404.html` has no canonical or `og:url`. Tags with empty values are left out.

**Versions.** The current release lives at `<url><base>`. Older ones live at `<url><base>versions/<version>/`, built with that as `--base-url`. With `canonical-version` set and different from `--version`, each page's canonical points at the same path under that version, and the page is `noindex`.

### Search

`search-index.json` loads on the first keystroke. A query matches by name. A query with `->` matches overload types, such as `string -> [] string`.

A name is scored against each term in this order: exact, then a prefix that ends a word (`time` in `time_of_day`), a bare prefix, a word inside the name, any letters, the `Module.name` path and the summary. Items of the module a term names get a small bonus, and a module is matched by the last part of its path. Foreign bindings score a quarter.

Search is a modal dialog opened by the search button, `/` outside text fields, or Cmd/Ctrl+K.

## Playground

Every site has a page at `playground` (`playground.html`). The header's Playground link and every example's "open in playground" link go to it. `[doc] playground` or `--playground-url` replaces them with another address. The page is still written. With `--no-playground` the page says it was built without the playground, and example links are left out. `jacket doc` never needs Node to build a playground site.

The page loads `runtime.json`, starts `assets/run-worker.js` and keeps the compiler warm in it.

- Run sends the files, the main file and `{ budget, args, stdin }` to `engine.play`, the request that the hosted playground made.
- Format runs the bundle's `jaifmt-playground.jai` driver with a generated `jacket.toml`.
- Hover, go to definition, messages and quick fixes come from `engine.lsp` in the same worker. A bundle without it leaves these off.
- Definitions in the standard library open in a read-only tab, fetched with `jai/source`.

**Files.** The Files panel is a tree: paths with `/` are folders, listed before the files beside them. The header has New File, New Folder and Collapse All buttons. Right-clicking an item, a folder or the empty part of the panel opens a menu with New File, New Folder and, on an item, Rename and Delete. F2 renames the focused item, Delete deletes it, and Escape closes the menu. A new name is typed in a field in the tree. Enter keeps it and Escape drops it. A name cannot be empty, already used, start or end with `/`, or contain `.` or `..` parts. The reason shows under the field. Renaming a folder moves every file in it. Deleting a file or folder that holds text asks first. The last file cannot be deleted. A folder with no files is kept in `work.folders` of the saved workspace until a file lands in it, and is not part of the address. Collapsed folders are kept for the session in `sessionStorage` (`jacket-playground-closed`). The tree rules are in `assets/playground-state.mjs`, the panel in `assets/playground-files.mjs`, and `tools/dev/playground_files.ts <url>` drives it in headless Chrome.

The target is fixed. The browser build interprets the program for WebAssembly, so there is no optimisation level or native target to offer.

| Control | Choices | Effect |
| --- | --- | --- |
| Examples (toolbar menu) | the bundle's `examples.json` | loads a workspace of one or more files |
| Step limit | 20 million, 200 million, 2 billion, 20 billion | interpreter budget; a program over it stops with "execution budget exhausted" |
| Arguments | text | the program's `argv` after its name; quotes group words |
| Standard input | text | the program's whole input |
| Messages | errors and warnings, errors only | which diagnostics the Problems list shows |
| Indent, Braces | 2, 4 or 8 spaces; same line or as written | `indent-width` and `brace-style` of Format |

State lives in the address fragment, so links are shareable:

- `#j1=<packed>` for the files and which one is open. A typical link is a fifth of the length of the code in base64.
- `#code=<base64url>` for a one-file program. This is the form example links use, and what the page writes when the code is over 64 KB.
- `files=<base64url JSON>&file=<name>` for several files over 64 KB.
- Then `example`, `limit`, `args`, `stdin`, `show`, `indent` and `braces`, when they differ from the defaults.
- `?code=` (raw text) is read too, for Zulip.

**Packed links.** `assets/playground-link.mjs` packs the code with a small compressor made for Jai. It predicts each bit from the text before it and from 14 KB of typical Jai lines, with weights learned ahead of time by `tools/browser/train_playground_link.ts`. The page fetches it, about 8 KB gzipped, when the code is first edited or shared or when a packed link opens. The lines and weights are in `assets/playground-link-data.mjs`. Links are kept forever, so the coder and its data never change: any change makes every `j1` link unreadable. An improvement gets a new key beside `j1`, and `j1` stays for reading. `tools/browser/test_playground_link.ts` holds links that must always open. A link that was cut short or changed does not open.

The last code and options are kept in `localStorage` (`jacket-playground`) and used when the address has none. The panel layout is kept in `jacket-playground-layout`, and the workspace edges, which drag one side at a time, in `jacket-playground-edges`. Below 720px the layout is a one-pane switcher.

### The browser compiler

`runtime.json` names the files of the browser compiler: `engine`, `wasm`, `formatter` (the jaifmt driver) and `examples` (the playground's index). `jacket doc` copies them, with `THIRD_PARTY_RUST.txt` (the licences of the Rust code in `jai_wasm.wasm`) and every example file the index lists, into `runtime/`. A site that already hosts the compiler can drop the copy and edit `runtime.json`. The site never loads the compiler from another host.

**Where the files come from.** A release archive holds the browser compiler in `playground/`, beside `jacket` and `stdlib/`, and `jacket doc` copies it into every site. It finds the folder the way `jaic` finds `stdlib/`: next to the real executable, after following links (a Homebrew `bin/` link included). Nothing is downloaded and no network is used.

If `playground/` is missing or incomplete, which means a broken install, `jacket doc` stops and names the folder it expected. Reinstall jacket, or pass `--no-playground` to build the site without it. It never builds a site without the playground unless you ask.

**In a checkout.** A `jacket` built from the repository has no `playground/` beside it. It uses `target/doc-runtime` of the checkout it was built from, and builds it there with `tools/browser/build_scripting_wasm.py --release` when it is missing (several minutes, the first time only; it needs `python3` and the pinned Rust toolchain with `rustup target add wasm32-unknown-unknown`). Delete `target/doc-runtime` to rebuild after changing the compiler.

`jacket doc --check` writes no site, so it never looks for the files.

**Your own bundle.** `--runtime <dir>` copies a bundle you built (`tools/browser/build_scripting_wasm.py --release --output <dir>`, see the browser build) instead, and tests the examples in its own `engine.mjs` under Node. It fails with the build command when a file is missing, `THIRD_PARTY_RUST.txt` included. The licence exception for documentation sites covers the released compiler only: a site that carries a compiler you modified has to offer its source.

## Publishing

You can publish a site under any license: the [license exception](../license.md) covers the browser compiler and the other files `jacket doc` adds, as long as you leave the compiler unmodified and keep its third-party notices.

The standard library site is served by GitHub Pages at https://jacket.matteopolak.com. `.github/workflows/docs-pages.yml` builds it with `jacket doc --base-url / --version <version> --source-ref <tag> --runtime <bundle>` (a bundle it builds in the same job, so the examples are also tested in the compiler the site ships):

- A release calls it from its `docs` job, which also attaches `jacket-docs-<version>.tar.gz`. The release's `pages` job deploys the site once the release is published, for the current release only.
- A manual run builds a tag or branch and deploys it. The default is the latest release tag, and a branch build shows the branch name as its version. To ship a site fix before the next release, build `main` with the release's version and Source links:

```sh
gh workflow run docs-pages.yml -R matteopolak/jacket -f ref=main -f version=0.38.0 -f source_ref=v0.38.0
```

- `-f deploy=false -f browser_checks=true` builds and checks a branch without deploying it.

Repository settings: Pages source "GitHub Actions", custom domain `jacket.matteopolak.com` (a `CNAME` record to `matteopolak.github.io`), and the `github-pages` environment allows `main` and `v*` tags. The Pages limit is 1 GB per site. CI runs `jacket doc --check` when the stdlib, the compiler or the docs change.

A successful build does not show that the public site serves it. To check a deployment:

1. Compare `gh api 'repos/matteopolak/jacket/deployments?environment=github-pages'` with the run's `headSha`.
2. Fetch the public home, a guide, a module and an item at their slashless URLs.
3. Check that a nonexistent nested path returns HTTP 404 with the custom page, and that an old trailing-slash item URL recovers to its slashless page.
4. Check that `sitemap.xml` (and every shard of an index) uses the configured origin, and that `robots.txt` references it.
5. Check that the 404 page has no canonical or `og:url`.

Never deploy a development branch over production to check.

## Customising the theme

`[doc] theme = "folder"` (or `--theme`) sets your own theme. Each file there replaces the built-in file at the same path, and new files are added. Hidden files are skipped. So overriding `assets/site.css` or `item.jai` is enough. A compile error in an override is printed as `jaic` reports it.

- `--emit-input in/` writes the view, so you can see what a template gets.
- Compare two builds with `python3 tools/dev/doc_diff.py OLD NEW`.
- Runnable examples: `ExampleCode` in `examples.jai` emits `<div class="ed"><pre class="code">…</pre></div>` when an example has a program id. Custom templates must keep that wrapper. JavaScript attaches one textarea to it.

## Command-line flags

| Flag | Default | |
| --- | --- | --- |
| `--out` | `out/doc` in the [output folder](output-folder.md) | replaced each run, only if `jacket doc` made it |
| `--base-url` | `/` | where the site is served, with both slashes |
| `--no-playground` | off | build without the playground |
| `--runtime` | none | a bundle you built, with `jai_wasm.wasm` and `engine.mjs`, in place of the released one |
| `PATH` | `[doc] path`, else the stdlib | the library to document |
| `--name`, `--logo`, `--icon`, `--repo`, `--playground-url` | the `[doc]` setting, else none | override `[doc]` |
| `--version` | none | the header's version; also turns on `since` labels |
| `--source-ref` | the checkout's commit | tag or branch for Source links |
| `--module` | all | build only these; broken links are then warnings |
| `--check` | off | build and check, write nothing |
| `--allow-broken-links` | off | warn instead of failing |
| `--site-url`, `--og-image` | `[doc] url`, `og-image` | override `[doc]` |
| `--theme` | `[doc] theme` | theme override folder, relative to the current folder |
| `--emit-input` | off | also write the view JSON to this folder |
| `--timings` | off | print each phase's time to stderr |

`JAIC_STDLIB` picks the standard library, as for `jacket test`. The default is the `stdlib/` of the project you run it in. The `[doc]` keys are listed above.

## What it needs

`jaic` (`-doc_model`, and compiling the theme), `stdlib/Extensions/Web` and `Extensions/Json` (the theme), `jacket-config` (the `[doc]` schema and path patterns), `pulldown-cmark`, `serde_json`, `sha2`, and `crates/jacket/src/test/doctest.rs`. The Run button needs module workers and WebAssembly. The compiler's wasm build is `crates/jai-wasm`.
