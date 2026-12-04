# Sources

Doc comments of the standard library and the [language reference](../language/reference/index.md) cite the public source of what they say. In the standard library a citation is the last line of a declaration's doc comment:

```jai
// Sources: [@code-112, src/hash.jai:88], [@code-9, lib/x.jai:12]
```

Each `[@key, location]` is a key from this folder and a place inside that source. At most three are listed, preferring repositories that are not forks, the most recently pushed, and different repositories. The language reference puts the same citations at the end of each rule.

## Keys

- `code-N`: public Jai code that uses the API. [`code.md`](code.md) has a `## code-N` entry with the repository URL and the commit; `location` is `path:line` in that repository at that commit.
- `<category>-N`: a public video, where `<category>` is its folder in the media inventory (`jblow-streams`, `jblow-talks`, `stream-archives`, `community-videos`). [`videos.md`](videos.md) has a `## <category>-N` entry with the title, URL, date and author; `location` is the time `h:mm:ss`, as in `[@jblow-streams-41, 1:02:33]`.
- `reddit-N`, `hn-N`, `x-N`, `gist-N`, `handmade-N`: a public post, thread, comment, gist or text. [`posts.md`](posts.md) has the entry; `location` is left out or is a line number.
- `keys.json` maps each source (`<repository URL>@<commit>`) to its key. It only grows: a source keeps its number, new sources get the next one, nothing is renumbered or removed. `media-keys.json` does the same for videos and posts, mapping `youtube:<video id>` or the post's own id (`hn:10352876`) to its key.
- A key cited in a comment must have a `## key` heading in this folder, and its location must fit the kind of source. `tools/ci/check_stdlib_sources.py` checks both and reports the public declarations that have no `Sources:` line yet.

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

`tools/sources/media.py` reads the extracted claims (see [the language reference](../language/reference/index.md#how-it-is-written)), gives every video and post that has a claim its key, and writes `media-keys.json`, `videos.md` and `posts.md`. A video's date is the one in the claim, else the upload date from `inventory/media-dates.json`. Only the sources with claims are listed; running it again changes nothing but newly filled dates.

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
