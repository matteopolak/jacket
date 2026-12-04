# Sources

Doc comments of the standard library and the [language reference](../language/reference/index.md) cite the public source of what they say. In the standard library a citation is the last line of a declaration's doc comment:

```jai
// Sources: [@tsoding/markut, src/main.jai:40], [@jblow-stream-2019-06-12-color-animation-editor, 1:02:03]
```

Each `[@key, location]` is a key from this folder and a place inside that source. At most three are listed. Code citations prefer repositories that are not forks, the most recently pushed, and different repositories. The language reference puts the same citations at the end of each rule.

## Keys

A key says what the source is, so a citation can be read without the catalogue. A key is given once and never changes, even when a title or date is corrected later.

- Code: `owner/repo`, lowercase, as in `tsoding/markut`. [`code.md`](code.md) has a `## owner/repo` entry with the repository URL and the commit; the location is `path:line` in that repository at that commit. A second commit of the same repository would get the first 11 characters of its commit as a suffix.
- Videos: `<channel>-<date>-<title>`, as in `jblow-stream-2019-06-12-color-animation-editor`. The channel is a short name (`jblow` for Jonathan Blow's own channel, `jblow-stream` for the unofficial stream archive, else the first words of the channel name), the date is the original one (`YYYY-MM-DD`, left out when unknown) and the title is up to six words of the video title. [`videos.md`](videos.md) has one `## key` entry per video with its URL, title and date; the location is a time (`h:mm:ss`) or range in it.
- Posts: `<site>-<date>-<title>-<id>` with the site `reddit`, `hn`, `x`, `handmade` or `gist`, as in `hn-2015-10-08-jai-primer-programming-language-games-10352876`. The id is the site's own item or comment id. [`posts.md`](posts.md) has one `## key` entry per post.
- When two sources would get the same key, the later one gets a short suffix from its id.
- `keys.json` maps each code source (`<repository URL>@<commit>`) to its key and `media-keys.json` maps each video and post (`youtube:<video id>`, `hn:<item id>`, ...) to its key. They only grow: a source keeps its key, new sources get theirs, nothing is renamed or removed.
- [`renamed-keys.json`](renamed-keys.json) maps the numbered keys used earlier (`code-112`, `jblow-streams-41`, `gist-1`) to the current ones.
- A key cited in a comment must have a `## key` heading in this folder. `tools/ci/check_stdlib_sources.py` checks that and reports the public declarations that have no `Sources:` line; `--require-sources` makes a public name without one an error.

## How citations are made

1. `jaic -check -emit_references` lists the library declarations a project uses, as the compiler resolved them. `tools/corpus/stdlib_references.py` runs it over the corpus and the reference repositories inside the sandbox ([upstream corpus](../tools/upstream-corpus.md#standard-library-references)). Projects that do not check are covered by the text audit.
   A repository marked `text-only` in `inventory/high-risk-review.tsv` of the sources folder (its static scan found build or generator code that would matter only if run) is never checked: the text audit reads its `.jai` files as text. A repository marked `excluded` there (it copies modules that ship with another compiler, or looks non-public) is kept out of `repos/github` and cited nowhere. Compiler output folders named `.build` are skipped.
2. `tools/sources/catalogue.py` merges both: compiler-resolved uses first, the text audit for the rest. Repositories that vendor standard-library modules are left out. It writes `keys.json`, `code.md` and `citations.json` (the chosen citations per declaration).
3. `tools/sources/write_sources.py` copies `citations.json` into the doc comments. Run twice, it changes nothing. It edits only `Sources:` lines and leaves a declaration without a doc comment alone.

```sh
PYTHONPATH=tools python3 tools/sources/catalogue.py --references refs --audit audit --sources "$JACKET_SOURCES"
PYTHONPATH=tools python3 tools/sources/write_sources.py
```

## Videos and posts

`tools/sources/media.py` reads the extracted claims (see [the language reference](../language/reference/index.md#how-it-is-written)), gives every video and post that has a claim its key (see [Keys](#keys)), and writes `media-keys.json`, `videos.md` and `posts.md`. A video's date is the one in the claim, else the upload date from `inventory/media-dates.json`. Only the sources with claims are listed; running it again changes nothing but newly filled dates.

```sh
PYTHONPATH=tools python3 tools/sources/media.py --claims "$JACKET_SOURCES/claims" --sources "$JACKET_SOURCES"
```

## Language reference

`tools/spec/write_spec.py` writes [`docs/language/reference`](../language/reference/index.md) from the claims, one page per section of `tools/spec/sections.toml`. It refreshes the video and post catalogue first, hashes each section's claims, and asks the model to rewrite only the sections whose hash changed (`tools/spec/state.json`). Every page is checked before it is kept: each sentence ends with one to three citations, each citation falls inside a claim of that section, code comes from the claims, and no source's words are copied. A page that fails is asked again with the problems listed, and keeps its old text if it still fails.

```sh
JACKET_SOURCES=/path/to/sources PYTHONPATH=tools python3 tools/spec/write_spec.py   # changed sections only
PYTHONPATH=tools python3 tools/spec/write_spec.py --only defer,using --force        # chosen sections
PYTHONPATH=tools python3 tools/spec/stats.py --claims "$JACKET_SOURCES/claims" --sources "$JACKET_SOURCES"   # claims per section
```

## Citing videos from claim pairs

`tools/sources/apply_pairs.py` adds a `Sources:` line to each public declaration that has none, from claims that were paired with it and checked (`pairing/out/verified.jsonl` in the sources folder: one `{claim, declaration, keep, why}` per line; only `keep: true` is used). Per declaration it lists up to three sources, different sources first and the newest first, each with the time of its claim. Videos and posts it cites that are not in the catalogue yet are added to it. Running it again changes nothing, and `--dry-run` only prints what it would do.

```sh
PYTHONPATH=tools python3 tools/sources/apply_pairs.py --sources "$JACKET_SOURCES" --dry-run
PYTHONPATH=tools python3 tools/sources/apply_pairs.py --sources "$JACKET_SOURCES"
```
