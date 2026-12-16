# jacket doc

`jacket doc` writes the API reference for a Jai library as a static website. The site has one page per module and per item, a search index, and any extra Markdown pages the project lists. The standard library's site is one such library, set up in the root `jacket.toml`.

Every doc-comment example gets a Run button that compiles and runs it in the browser with the playground's compiler build. Nothing `jacket doc` makes is committed. A release builds the site, attaches `jacket-docs-<version>.tar.gz` and deploys it to https://jacket.matteopolak.com.

Writing docs and examples is in the [documenting chapter](../book/documenting.md). This page is the reference for the tool and for how the site is built.

```sh
jacket doc                                  # the [doc] library of the nearest jacket.toml, else the standard library
jacket doc path/to/my_lib                   # a module (folder with module.jai) or a folder of modules
jacket doc --module String --module Basic   # just these, for a quick look
jacket doc --check                          # build in memory and check links only
```

Flags are in the [command-line reference](../reference/tools.md#documentation) and in [Command-line flags](#command-line-flags) below. Without `--runtime` the Run buttons are disabled, and hovering one says why.

To view the output, serve it with a static server that finds `/api/Basic/print` in `api/Basic/print.html`. `python3 -m http.server` does not do that. These do:

```sh
npx serve target/out/doc
python3 tools/dev/doc_serve.py        # in this repository
```

Links are absolute from `--base-url`, so opening the files from disk won't style them.

## Settings: `[doc]` in `jacket.toml`

`jacket doc` with no path documents the `[doc]` library of the nearest `jacket.toml`, looking up from the current folder. If there is none, it documents the bundled standard library with no settings. With a path, the nearest `jacket.toml` above it applies only if its `[doc]` is for that folder. Otherwise the site uses defaults. Paths and patterns are relative to the `jacket.toml`. Flags win over settings.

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
console-files = ["docs/assets/readme/screens.md"]   # not published; its console blocks are run and checked, and `svg=` blocks written as images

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
- the "Tools", "Lint rules" and "Format rules" sections, generated into `docs/reference/` and `docs/tools/jaifmt-rules.md`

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

### Special blocks in guides

**Before and after.** Two fences in a row, ```` ```jai before ```` then ```` ```jai after ````, render as one block split by a line ("Before", "After"). The block is stacked under 700px. Words after `after` are shown as the settings used: `indent-width=2` reads "After, with `indent-width = 2`".

**Example, finding and fix.** A ```` ```jai example ```` fence, optionally followed directly by a ```` ```diagnostic ```` fence and a ```` ```jai fixed ```` fence, renders as one card with a caption over each block ("Example", "Diagnostic", "Fixed"). `docs/reference/lint-rules.md` is written that way. In a diagnostic, `-` marks a removed line of a fix preview.

Code on these pages never scrolls sideways: a long line wraps, breaking at a space where it can. Jai fences are highlighted (see [Name colours](#name-colours)). Other fences are plain (usage lines, shell output).

### Name colours

Every Jai block on the site colours its names by what they are: types (`.t`), procedures and macros (`.f`), variables, parameters and constants (`.v`), fields (`.p`), enum members (`.e`) and modules (`.m`). Both themes define each colour in `site.css`. This covers doc-comment examples, book and guide blocks (editors, `fragment` blocks, `example`, `fixed`, `before` and `after` fences) and API declarations.

- **Checked blocks.** `jacket doc` type-checks each block's program and takes the class of every name the checker resolved. No code is generated or run, and blocks marked `no_run`, `ignore`, `skip_on(wasm)` or `compile_fail` are checked too. A block that does not compile keeps the names the checker got to.
- **Which program.** A doc-comment example is checked as `jacket test` builds it. An editor block is its program. Any other block is checked as `jacket test` checks an example without a `main`: its `#import` and `#load` lines first, the rest as the body of `main`, with `Basic` imported.
- **Speed.** Programs are checked 24 at a time, each as a module of one program, so the standard library is checked once per batch. A program the batch could not read is checked on its own. `--timings` reports this phase as `names`. `--check` skips it.
- **Language server.** An editor block that ran under `--runtime` takes the language server's colours and inlay hints instead.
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

- **What runs.** `jacket` (this one), `jaic` and `cat`, without a shell. The folder of this `jacket` comes first on `PATH`, so a build program that runs `jacket test` runs the same one. Quotes group words, and `|`, `>`, `$` and globs are errors. Commands run in turn in `cwd=`, which is relative to the guide's folder (the guide's own folder without it). Stdout and stderr are merged in order, and colour is forced. `JAIC_PROGRESS=plain` is set, which gives the header, rows and verdict a terminal shows without the redrawn live line. `CI`, `NO_COLOR`, `JAIC_DIAGNOSTICS` and `COLUMNS` are unset. Files the commands make are removed afterwards. Changing a file that was there is an error.
- **Comparing.** Line ends, trailing spaces and blank lines at the end are ignored. Times (`12 ms`, `0.21 s`) match any time. A header keeps only its name, and a build's phase rows and `toolchain` row are not compared, since which of them show depends on how long each took. The diff names the guide's line.
- **Colours.** The Markdown holds plain text. What the commands printed, escapes and all, is kept beside the guide in `<guide>.console.json`. The site renders its SGR colours (bold, dim, the 16 colours) as `ansi-*` spans under a "Terminal" caption. A block whose capture is missing or stale is an error and renders as plain text. A capture is stale when its text or its colours differ from what the commands print now. Colours never come from guessing.
- **`cache`.** A ```` ```console cwd=... cache ```` block is run only when its capture is missing or no longer matches its text, so `jacket doc` keeps what it printed once. Use it for output that depends on the machine: timings, installed cross tools, the toolchain cache. To run one again, edit its text or delete its capture.
- **`jacket doc --accept`** writes what the commands printed into the guides and the captures. A block whose text still matches, apart from times, is left alone.
- **`svg=NAME`.** Also writes the block's capture as `NAME.svg` beside the guide, for pages that can't show the site's colours, such as the README.
  - The text stays text, and the 16 colours follow the terminal palette.
  - A `prefers-color-scheme` rule switches between a light and a dark palette. Each colour is at least 4.5:1 against its background, checked by a unit test.
  - The image paints its own background, so it reads on a page of either scheme.
  - A missing or stale image is an error. `jacket doc --accept` writes it.
  - Blocks that are not in a published guide go in a file listed in `[doc] console-files`. `docs/assets/readme/screens.md` is the README's, and the folders it runs in are `docs/examples/readme/`.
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

**Line numbers.** Every code block of more than one line shows line numbers, except shell sessions, console output, diagnostics and plain text. Editor blocks number their lines beside the code, and the numbers follow the text as it is edited, and the gutter is hidden while the code is one line. A block that cannot run (a build without `--runtime`, or a skipped fence) is numbered like the blocks below. Other blocks (Learn pages, the language reference, tools pages and API examples) have one `<span class="ln">` per line, and `site.css` draws each number as generated content in the span's padding. A wrapped line keeps its number on its first row, and selecting or copying never includes the numbers. They need no JavaScript. `example::numbered` decides which blocks are numbered.

**Language server in the page.** An editor block shows these as soon as the page loads, with no server running: line numbers, the error underlines and gutter icons that the playground draws, the server's colours for names, its inlay hints and its hover text.

- `jacket doc --runtime` collects them while it runs each block, by asking `engine.lsp`. What ships equals what the live server says about the unedited text.
- A block with diagnostics carries them in `data-marks` on its `figure.ex` as `[line, char, endLine, endChar, severity, message]` tuples. Blocks with none carry nothing.
- Names are coloured in the HTML by their semantic token type. Without `--runtime`, the type checker colours them ([Name colours](#name-colours)).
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
- `docs/book/calculator/<chapter>.jai` holds the calculator as each chapter leaves it. `<chapter>-<n>.jai` holds a version from partway through, and `fails/<chapter>.jai` a version that a `compile_fail` block shows, which the linter skips.

**Run while building.** `jacket doc` runs every editor block before it renders, with the engine that tests examples (`--runtime`: the bundle under Node; otherwise `jaic -interp -os wasm`). It writes what the block printed into the pane: the text, or a muted "No output".

- A status icon in the pane's corner is a check (tooltip "Ran"), or a red cross and a red edge for a failure ("Failed").
- Compiler messages are coloured as diagnostics, and the numbered source lines in them as Jai code.
- The page shows the output without JavaScript and without the bundle.
- A block that fails stops the build with its file and line, unless its fence marks it. `compile_fail` means the output is the compiler's message, coloured as a diagnostic. `should_fail` means a failure at run time.
- A block marked to fail that runs is an error too.
- A block without a `main` is an error that asks for `fragment`.

**Not run.** `skip_on(wasm)` (code the browser can't run: files, threads, sockets), `no_run` and `ignore` show the block with a disabled Run button that says why, and no pane. To show such a program's output, use a `console` block that runs it from `docs/examples/`. `--check` and `--no-test-examples` run nothing, and the panes wait for Run.

**In the page.**

- The editor is made when the pointer comes over the code, on a touch, or when the code gets focus. It is a focusable block labelled "Example code, editable". The compiler loads on the first Run.
- Run, or <kbd>Ctrl</kbd>+<kbd>Enter</kbd> in the editor, replaces the pane with the reader's own run. The old output stays, dimmed, with a spinner in the corner while it compiles. The pane then eases to its new height (at once under `prefers-reduced-motion`).
- Workspace files in a message are named relative to the workspace (`main.jai:4:18`).
- Without `--runtime`, Run is disabled and the panes keep the build's output.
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
- Without `--runtime`, examples run in `jaic -interp -os wasm`, three at a time.
- With `--runtime`, they run in the bundle's own `engine.mjs` under Node, which is what the browser loads. `--runtime` is an error when `node` is not on `PATH` and when the library has extra import folders.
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
| `examples/<id>.json` | the parts of each example's program, for Run and the playground link |
| `runtime/`, `runtime.json` | the browser compiler (`--runtime`) and where pages look for it |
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

The library's own folder is passed to `jaic` as `-import_dir`, so its modules can import each other. The nearest `jacket.toml`'s `[project] import_path` follows, as for `jacket build` and `jacket test`. Then come any flags after `--`:

```sh
jacket doc lib -- -import_dir vendor
```

Relative paths are read from the current folder. Every `jaic` run of the build takes these flags: the model, the wasm check and the interpreter that tests examples. Put only import folders there. A `-os` or `-cpu` would fight the wasm check. The model finds imports through those folders and then the standard library, so a type from another module of the library links to its page.

### Module pages

- **Module parameters.** Each `#module_parameters` of the module's files becomes a "Module parameters" section before the items. It shows name, type, default, and the doc comment above or after the parameter. Put one parameter per line so each has its own comment. Names in the type and default link to what they resolve to. `jaic -doc_gaps` does not count them. Declarations in a `#module_parameters` body (an enum a parameter's type needs) are ordinary items, and `#scope_file` or `#scope_module` inside the body hides them as at the top level.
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

- What a page says comes from the doc comment ([doc comments](../compiler/doc-comments.md)).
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

Every site has a page at `playground` (`playground.html`). The header's Playground link and every example's "open in playground" link go to it. `[doc] playground` or `--playground-url` replaces them with another address. The page is still written. Without `--runtime` the page says how to build a bundle, and example links are left out. The `jacket` binary never needs Node: `--runtime` only copies files.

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

- `#code=<base64url>` for a one-file program. This is the form example links use.
- `files=<base64url JSON>&file=<name>` for several files.
- Then `example`, `limit`, `args`, `stdin`, `show`, `indent` and `braces`, when they differ from the defaults.
- `?code=` (raw text) is read too, for Zulip.

The last code and options are kept in `localStorage` (`jacket-playground`) and used when the address has none. The panel layout is kept in `jacket-playground-layout`, and the workspace edges, which drag one side at a time, in `jacket-playground-edges`. Below 720px the layout is a one-pane switcher.

### The browser compiler

`runtime.json` names the files of the browser compiler: `engine`, `wasm`, `formatter` (the jaifmt driver) and `examples` (the playground's index). They come from the bundle that `tools/browser/build_scripting_wasm.py --release --output <dir>` writes ([browser build](../browser/playground.md)).

`--runtime <dir>` copies `jai_wasm.wasm`, `engine.mjs`, `jaifmt-playground.jai`, `examples.json` and every example file the index lists into `runtime/`. It fails with the build command when one is missing. A site that already hosts the compiler can drop the copy and edit `runtime.json`. The site never loads the compiler from another host.

## Publishing

The standard library site is served by GitHub Pages at https://jacket.matteopolak.com. `.github/workflows/docs-pages.yml` builds it with `jacket doc --base-url / --version <version> --source-ref <tag> --runtime <bundle>`:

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
| `--runtime` | none | folder with `jai_wasm.wasm` and `engine.mjs` |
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

## Changing it

### How a site is built

1. **Facts from the compiler.** `jaic -doc_model <dir>` (`crates/jaic-syntax/src/doc_comments/model.rs`) reads a library with the language server's parser and prints a JSON model: public constants, aliases followed to their targets, overloads, parameter and result types, doc comments with links resolved, fields and members, platform limits, and for each type name the declaration the compiler resolved it to. A module with a public top-level `#insert` is also run once ([Top-level `#insert`](#top-level-insert)).
2. **The view (Rust).** `crates/jacket/src/doc/` works out everything a page shows and writes it as JSON: `site.json`, `modules/<n>.json` (a module page and its item pages) and `guides/<n>.json`.
   - `view.rs` holds the structs and `view/build.rs` fills them.
   - `site.rs` decides where pages live, signatures and links.
   - `categories.rs`, `markdown.rs`, `highlight.rs`, `search.rs`, `since.rs` and `metadata.rs` do the rest.
   - Prose, highlighted code and linked signatures arrive as ready HTML in `*_html` fields. Everything else is plain data.
   - A type name links to the item the compiler resolved it to, never by matching the name.
3. **The pages (Jai).** The theme in `crates/jacket/src/doc/site/` is a Jai program on [Extensions/Web](../extensions/web.md). It reads the view, renders every page with `render_parallel` (a job per module, big modules split into chunks), copies the assets and runs the link check. Components are procedures named after what they draw (`ItemRow`, `Crumbs`, `RenderSidebar`). Each page kind supplies its own `Side`, `Main` and `Toc`. `contract.jai` mirrors `view.rs`, and both sides check `format`.
4. **Examples.** A ```` ```jai ```` fence is read by `test::doctest::fenced`, the function `jacket test` uses. The Run button's `examples/<id>.json` holds the program that `jacket test` builds as the text around the example (`head`, `middle`, `tail`, from `doctest::generate_template`), the same for the playground program (`open`) and the playground URL. The page puts the example's current text into the hole. `fill` in `site.js` mirrors `Template::fill`, and a unit test keeps both equal to `generate` and `standalone`.
5. **Search.** Rust writes `search-index.json`.

**Running the theme.** The theme's files are embedded in `jacket` (`crates/jacket/build.rs`). On first use `jacket doc` writes them to `<user cache>/jacket/doc-site/<key>/` and compiles them with `jaic -o`. The key hashes the jacket and jaic versions, the theme files, any overrides and `stdlib/Extensions/Web`, so later runs reuse the binary. The user cache is `~/Library/Caches` on macOS, `$XDG_CACHE_HOME` or `~/.cache` on Linux, and `%LOCALAPPDATA%` on Windows. A `jaic` without the native backend can't build the theme. `jacket doc` then stops with an error asking for one and does not interpret the theme. The view goes to a temporary folder that is deleted afterwards, and `--emit-input <dir>` keeps it. Rust itself writes `search-index.json`, `examples/`, `versions.json`, `runtime/` and the logo. `--timings` shows the phases.

### Where each feature lives

- **Pipeline entry points.** `compile::project_flags` supplies the import flags, as for `jacket build` and `jacket test`. `docs::unresolved::unresolved` finds unresolved links, which the model JSON lists as `unresolved`. `module_files::publishing_modules` finds the module that publishes an imported name. `type_links.rs` checks that every type has a page.
- **Slashless names.** `case_folders` in `site.rs`.
- **Module facts.** `Module::support` in `doc/model.rs` and `platforms` in `view/build.rs` compute platform chips. `.pf` in `site.css` styles them. `limits` and `holds_on` in `model.rs` and `Module::item_missing` compute item chips. `Module::item_support` computes item pages.
- **Overloads.** `notes` in `OverloadView`, `model_overloads.rs` in jaic-syntax.
- **Linked types.** `Item.refs` from the model, `Site::type_html`, `model_resolution.rs`.
- **Definitions per branch.** `variants` in the model JSON, each with its own `platforms`, and `defined_on` for the first. In the view: `Variant_View`, `variant_views` in `view/build.rs` (anchors start with `d<n>-m-`) and `RowVariant`.
- **Declarations.** `declaration` and `decl_refs` in the model JSON, `highlight::declaration` for links, `commented_declaration` in `view/build.rs`, `Item::member_lines` in `doc/model.rs`, and `:target` in `site.css`. The model gives each member its `line` in the declaration, counted after the comments are removed.
- **Private types.** `Module.private` in `doc/model.rs`.
- **Top-level `#insert`.** `jaic::doc_inserts`, `ide_facts::top_level_inserts`, `IdeFacts::insert_sources`. Generated text: `generated_path` and `generated_origin` in `doc_comments/model.rs`, `model::source_place`, `GeneratedBadge` and `GeneratedDot` in `parts.jai` (colour `--generated`). Failures: `unexpanded` in the JSON, `unexpanded_warnings` in `doc/mod.rs`, `MAX_NESTED_INSERTS`. Missing docs: `undocumented_generated`.
- **Alerts.** `markdown::segments`, `.markdown-alert-*` in `site.css`.
- **Badges.** `ExperimentalBadge` in `parts.jai`, `Site::new` for inheritance, `CategoryBadge`, `CategoryStyle` in `shell.jai` with classes `.cat-N`, and `.dot` in `site.css`. In the search index, a row's flags hold one more than the badge's category index above the low three bits, and `cats` lists each category's badge and tip. The Foreign flag is bit 2 (`ForeignBadge` in `parts.jai`, `search.rs`, `site.js`) and Generated is bit 4.
- **Module links.** `Site::module_for_link`, `Module::import_name`.
- **Search order.** `byName` in `site.js`. `tools/dev/test_doc_search.ts` runs the real `load` and `byName` over a small index.
- **Rail.** `outline()` in `site.js` marks items with `--bar-y` and `--bar-h`.
- **Contents and neighbours.** `view/guide.rs` (`collect_book`, `Site::extra_nav`) builds the book. `collect_book` records the order, `neighbours` picks the pair, and `PageNav` in `site/guides.jai` draws them (`.pager` in `site.css`).
- **Console blocks.** Rendering of `svg=` images is in `doc/console_svg.rs`. The `world=` setup is in `doc/world.rs`.
- **Metadata.** `metadata.rs` works out the facts into each page's `head` in the view, and `HeadMeta` in `shell.jai` writes the tags.
- **Playground page.** `doc/playground.rs` makes `playground.html`. Its markup is the theme's `site/playground.jai`. Its behaviour is in `assets/playground.js`, `assets/playground-layout.js` and `assets/playground.css`. The session, diagnostics, squiggles and hover popover live in `assets/editor-lsp.mjs`, shared with the doc editors.
- **Editor blocks.** `run_examples.mjs` asks `engine.lsp` through `factsOf` in `assets/editor-lsp.mjs`. Names are coloured by their semantic token type (`ROLES` in `editor-lsp.mjs`; `semantic.rs` gives other blocks the same classes, and `highlight::jai` writes them). `assets/doc-lsp.mjs` draws hovers and starts the server. `HOVER` and `hoverTip` in `editor-lsp.mjs` hold the popover timing for both the page and the playground. Styles are `.ed.num`, `.dg-flag`, `.dg-sq` and `.dg-tip` in `site.css`.
- **Messages and their notes.** A message keeps its notes that have a place (`notes`, from the server's `relatedInformation`); the hints the server publishes at those places (`data.related`) are dropped, since the editors draw them from the message. A page's mark carries the notes as a seventh element. Each note's place gets a green underline (`.dg-sq.note`). Pointing at the message or at any note's place shows the same popover (`renderProblem`): the severity in its colour, the message, a row per place with the pointed one marked "here", then the `note:` and `help:` lines. A place the editor shows is a button that moves the caret there (another file of the playground opens).
- **Layout.** Compiler messages are coloured by `highlight::diagnostic`. Code wraps in the editors and the playground too. `jacketLayout` in `site.js` measures where the code draws each offset of its text, from Range rects on the `pre`'s text nodes less hidden lines and inlay hints. The caret, the current-line bar, the selection, clicks, underlines, gutter icons and line numbers are placed from it, so they hold at any width. `jacketNumbers` writes an example's line numbers with a blank row under each number for every extra row its line wraps to. Without JavaScript, numbered code does not wrap. `jacketCaret` in `site.js` draws the caret. `jacketFollow` scrolls the code under a textarea with it. On touch screens the textarea is 16px, so phones do not zoom into it, and drawn scaled by `--k` to the code's size; the book and the playground both do this. `site.js` recolours typed text with a small copy of `highlight.rs`'s rules. The run's markup and message colouring come from `assets/output.mjs`, which prints the same HTML as `ExampleOutput` (in `site/examples.jai`) and `diagnostic`. `tools/browser/test_example_output.ts` and the `matches_the_browser_colouring` unit test check both against `site/tests/fixtures/output.json`.

### Adding to the site

- **A fact the compiler should supply:** change `model.rs` in `doc_comments/` and the JSON it prints, then `doc/model.rs`.
- **A new value on a page:** change `view.rs`, `view/build.rs` and `contract.jai` together.
- **Layout and colours:** `doc/site/assets/site.css`. Colours are custom properties at the top, with a dark set. Run `test_doc_palette.py` after changing one.
- **Behaviour:** `doc/site/assets/site.js`, which only adds to pages that read fine without it. It reads the header's height into `--header-offset` (61px until it runs). Lint and type checks are in [doc site assets](doc-site-assets.md).
- **Markup:** the Jai theme, in `shell.jai` (head, header, footer, layout), `sidebars.jai`, `index.jai`, `module.jai`, `item.jai`, `guides.jai`, `examples.jai`, `playground.jai` and `parts.jai` (badges, crumbs, Source links). Markup tests are in `site/tests/suite.jai` with JSON fixtures. `cargo test -p jacket doc::` runs them. They need a built `jaic` beside `jacket` and are skipped otherwise. `jacket test --path crates/jacket/src/doc/site` runs them too.
- **Words with their own casing** go in `WORDS` in `model.rs`.
- **A new playground control:** add the element with `data-opt="<key>"` to `playground.jai`, the key to `Options` and `DEFAULTS` in `playground.js`, and use it where the request is built. Keep only options the engine honours.
- **Search icons:** result icons come from `assets/icons.svg` (`k-proc`, `k-module`, `k-type`, `k-const`, `enter`). To add a kind, add a symbol and a `.kind.k-<kind>` colour in `site.css`. Search-row classes are prefixed (`hit-sig`) where a page class of the same name would style them.
- **Page chrome ids** (`search-q`, `search-results`, `theme-toggle`, `ver-button`, `main-content`) contain a `-` so they can never equal an item's anchor, which is its Jai name.
- **The sidebar's item list.** An item page's sidebar holds up to five items of its group around the current one. `early.js` fills in the rest from `assets/nav/<module path>/<group>.html`, shared by every item page of the group. The list's padding (`--before` and `--after`, 30.5px a row in `site.css`) reserves the missing rows so the sidebar never changes height. Change that constant if the row's font, padding or gap changes (`ItemNavList`, `WriteItemNav` in `sidebars.jai`).
- **Sidebar and drawer.** The sidebar is one `<dialog class="side" id="side">`. It is open beside the page from 900px up. Below that it is a bottom sheet opened by `#modules-btn` with `showModal()` (`setupDrawer` in `site.js`). `early.js` closes it before first paint on a narrow screen. Closing slides the sheet down first (`.closing`, then `close()`), and focus returns to the button. Without scripts the sidebar stays open above the page. If you change the 900px breakpoint, change it in `site.css`, `setupDrawer` and `early.js` together.
- **Moving between pages.** `site.js` prefetches a page inside the site when the pointer rests on its link (65 ms) or it gets focus. A click swaps in `<main>`, the outline, sidebar, title and description without a page load, through `document.startViewTransition` (skipped under reduced motion). Back and Forward restore each page's scroll (`history.state.y`). Per-page setup is `setupPage` and runs again after each swap. Listeners on `window` take its `AbortSignal`. Links with a modifier key, a `target`, or outside `--base-url` load normally, and so does any page that fails to fetch.
- **Long blocks.** A `.fold` taller than 440px shows its top with a faded edge and a "Show more" button. The first six folds are measured by an inline `fold()` call while the page loads (`EARLY` in `shell.jai`) so the top never flashes. `site.js` measures the rest in one pass.
- **Big pages.** The rail's scroll handler binary-searches the headings for the visible range, touches only entries that changed and reads positions before writing. A marked entry only changes colour, so marking never triggers a layout. A `font-weight`, `text-shadow` or `content-visibility` change on rail entries brings the cost back. The SDL3 page has about 78k elements.

### Accessibility and layout checks

The site targets WCAG 2.2 AA: landmarks, a skip link, one `h1` per page, real lists and buttons, `aria-expanded` on folds and nav categories, layouts that work at 320px, smooth scrolling only without reduced motion, and a tab stop on wide tables and field lists so they can be scrolled.

- **Colour.** Every colour in `site.css` and the theme is `oklch(L% C Hdeg)`, and stylelint enforces the notation. `tools/dev/test_doc_palette.py` checks every colour token in both themes at 4.5:1 for text.
- **Whole-pixel rows.** Every row in the sidebar and the outline has a whole-pixel height (`line-height` in px, not a ratio). A part-pixel row is rounded differently in the page-change transition's snapshot than on the page and would jump.
- **CI.** `docs-pages.yml` runs two Chrome checks after the build. It needs Chrome, and `CHROME_PATH` overrides its location.
  - `tools/dev/doc_a11y.ts <url>` runs axe-core on six pages in both themes at 1280px and 320px, and with the drawer open at 320px.
  - `tools/dev/doc_layout.ts <url>` loads a sample of page kinds at 1280px and 375px in both themes. It fails on any `layout-shift` entry or any key box that differs between a frame and where the page settles. Its scenarios are a fresh load, a reload after scrolling, leave and Back, in-page swaps and the drawer. It holds `site.js` back 250ms (`--script-delay`) so a frame paints without it, as on a slow connection. A page-kind sample takes about two minutes. `--all --every 600` samples every 600th page.
  - Serve the site with `tools/dev/doc_serve.py`.
  - `DOCS_BROWSER_CHECKS=false` disables both. An opted-out run is no browser evidence. Validate a repair with a manual run, `browser_checks=true` and `deploy=false`.
- **First paint.** Anything that must be right at first paint belongs in `early.js` or the markup, not `site.js`.
  - The outline's column is held open by `body > .wrap[data-toc]::after` until the outline is parsed. The template sets `data-toc`, and `swap()` copies it.
  - `early.js` closes the drawer and restores saved groups as their nodes are parsed, and drops the buttons of folds that fit.
  - `jacketRestore()` (after the footer) finishes a scroll restore that the unparsed footer cut short.
  - Runnable examples render their `.ed` wrapper before paint. `site.js` only adds the textarea.
- **Playground.** `tools/dev/playground_files.ts <url>` drives the playground in headless Chrome: the file tree (create, nested create, rename, delete, name checks, menu, reload), the language server's name colours, the hover popover at the edges of the editor and of a short window, and the editor, output and navigation at 375 px. The file-tree steps need no compiler bundle, so a stub `--runtime` folder is enough there; the colour and popover steps need the real bundle.
- **Unit tests** that need no Chrome: `node --test tools/dev/test_chrome_startup.ts tools/dev/test_doc_samples.ts tools/dev/test_doc_sidebar.ts tools/dev/test_doc_search.ts tools/dev/test_doc_editor.ts`.

## What it needs

`jaic` (`-doc_model`, and compiling the theme), `stdlib/Extensions/Web` and `Extensions/Json` (the theme), `jacket-config` (the `[doc]` schema and path patterns), `pulldown-cmark`, `serde_json`, `sha2`, and `crates/jacket/src/test/doctest.rs`. The Run button needs module workers and WebAssembly. The compiler's wasm build is `crates/jai-wasm`.
