# The GitHub wiki

The [wiki](https://github.com/matteopolak/jacket/wiki) is the docs as pages GitHub renders. `tools/wiki/sync.py` writes every page from the repository; nobody edits a wiki page. A page that reads badly is fixed in the doc it comes from.

## What goes where

| Wiki section | Source | Pages |
|---|---|---|
| Learn | `docs/book/`, in the order of `docs/book/README.md` | `Learn`, `Learn-<chapter>` |
| Language reference | `docs/language/`, in the order of `docs/language/index.md` | `Language-reference`, `Language-<topic>` |
| Tools | the user guides listed in `TOOL_GROUPS` in `sync.py`, plus the command-line and lint rule references | `Tools`, `Tools-<guide>`, `Tools-Lint-rules-<category>` |
| Standard library | one page per module `jacket doc` documents | `Standard-library`, `Stdlib-<module>` |

`Home` is made of the intros of those docs, and `_Sidebar` lists the sections. The standard library is grouped as on the docs site.

- Page names are the title with spaces as hyphens and no punctuation (`Language-Arrays-and-slices`, `Stdlib-Extensions-Json`). A link between docs becomes a link between pages, with its `#fragment`. A link to a repository file that is not a page goes to GitHub, and an image to its raw file.
- A chapter of the book links to its page on the docs site, where its programs run. Code blocks are plain `jai` blocks. A `console` block shows the output recorded in `<chapter>.console.json`, without colours.
- Each paragraph of the language reference ends with numbered links, `1 2 3`, restarting in every paragraph. One opens the cited video at the minute, the code at the line of the catalogued commit, or the post. They come from `docs/sources/` by the rules of `crates/jaic-syntax/src/citations.rs`. A key the catalogue lacks stops the sync with the file and line.
- A module page has its doc comment, its `#import` line, its parameters, and a table of its public declarations with a one-line summary, under a link to the module's page on the docs site. Declarations with no description are counted, not listed.
- Sections of a doc named `Changing it` are for maintainers and stay out. Which tool docs are on the wiki is the `TOOL_GROUPS` list. A guide marked `split=True` there (the lint rules) gets one page per `## ` section, and links to its headings go to the page that holds them.

## Running it

The module pages come from `jaic -doc_model`, so the sync needs a `jaic`. It needs no LLVM:

```sh
cargo build --release --no-default-features -p jaic-cli
PYTHONPATH=tools python3 tools/wiki/sync.py --jaic target/release/jaic --out /tmp/wiki-pages
```

`--out DIR` writes the whole page set into `DIR` and removes the `.md` pages the docs no longer make. Same docs, same bytes. It never touches the pages other scripts own (`FOREIGN_PAGES`): `Scheduled-checks.md` ([scheduled checks](scheduled-checks.md)) and `Benchmarks.md` with the `benchmarks/` folder ([wiki benchmarks](wiki-benchmarks.md)).

`--push` clones the wiki into a temporary folder, syncs into it, and pushes a `Sync from <commit>` commit when something changed. It reads the token from `GH_TOKEN` or `GITHUB_TOKEN` and gives it to git through its environment. GitHub creates the wiki repository when the first page is saved in the web UI; before that the clone fails, and the message says so. `--also COMMAND` runs a command on the folder (`{wiki}`) before the commit.

The `wiki` workflow runs `--push` on every push to `main` that changes `docs/`, `stdlib/` or `tools/wiki/`. Tests: `PYTHONPATH=tools python3 -m unittest discover -s tools/wiki`.
