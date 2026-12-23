# Sources

Doc comments of the standard library and the [language spec](../spec/) cite the public source of what they say. In the standard library a citation is the last line of a declaration's doc comment:

```jai
// Sources: [@tsoding/markut, src/main.jai:40], [@jblow-stream-2019-06-12-color-animation-editor, 1:02:03]
```

Each `[@key, location]` is a key from this folder and a place inside that source. `jacket doc` pages and editor hovers show each one as a link to that place: code opens at the line at the catalogued commit, a video at the cited time, a post or spec at its page (`jaic_syntax::citations` reads the `## key` entries below). At most three are listed, most important first (see [Manifests](#manifests)). The spec numbers its citations instead: a rule ends with `[1][2]`, and the lines `[1]: @key 0:20:14` at the end of the page say which source and place each number is (see `tools/spec/build.py`).

## Keys

A key says what the source is, so a citation can be read without the catalogue. A key is given once and never changes, even when a title or date is corrected later.

- Code: `owner/repo`, lowercase, as in `tsoding/markut`. [`code.md`](code.md) has a `## owner/repo` entry with the repository URL and the commit; the location is `path:line` in that repository at that commit. A second commit of the same repository would get the first 11 characters of its commit as a suffix.
- Videos: `<channel>-<date>-<title>`, as in `jblow-stream-2019-06-12-color-animation-editor`. The channel is a short name (`jblow` for Jonathan Blow's own channel, `jblow-stream` for the unofficial stream archive, else the first words of the channel name), the date is the original one (`YYYY-MM-DD`, left out when unknown) and the title is up to six words of the video title. [`videos.md`](videos.md) has one `## key` entry per video with its URL, title and date; the location is a time (`h:mm:ss`) or range in it.
- Posts: `<site>-<date>-<title>-<id>` with the site `reddit`, `hn`, `x`, `handmade` or `gist`, as in `hn-2015-10-08-jai-primer-programming-language-games-10352876`. The id is the site's own item or comment id. [`posts.md`](posts.md) has one `## key` entry per post.
- Specs: `spec-<publisher>-<document>`, as in `spec-macos-sdk-mach-o-loader-h`: a published header or format document that defines the name. [`specs.md`](specs.md) has one `## key` entry per spec with its title, publisher and URL, and `specs.json` says where each header is read from; the location is the name as the document defines it.
- When two sources would get the same key, the later one gets a short suffix from its id.
- `keys.json` maps each code source (`<repository URL>@<commit>`) to its key and `media-keys.json` maps each video and post (`youtube:<video id>`, `hn:<item id>`, ...) to its key. They only grow: a source keeps its key, new sources get theirs, nothing is renamed or removed.
- A key cited in a comment must have a `## key` heading in this folder. `tools/ci/check_stdlib_sources.py` checks that, checks the lines against the [manifests](#manifests), and fails on any public declaration or module parameter that has no `Sources:` line.

## Modules that follow a format

A module whose constants and types come from a published header or format document names that document once, in the comment block at the top of its `module.jai`:

```jai
// Format sources: [@spec-sysv-gabi-elf], [@spec-microsoft-pe-format]
```

Each key has a `## key` heading in [`specs.md`](specs.md) (`specs.json` lists the documents). The line covers the module's constants, structs, enums and aliases; the checker counts them as sourced without a `Sources:` line each. Procedures and variables still need their own citation. The line is read only inside the first comment block of the file, and a declaration the document does not define does not belong in such a module.

## Manifests

The `Sources:` lines are generated, never written by hand. `docs/sources/citations/` holds the stored sources: one manifest per origin, each line a citation of one declaration, sorted:

```json
{"declaration": "Basic.print", "key": "jblow-2015-05-08-replacing-printf-part-3", "locator": "1:55:48", "tier": "spoken", "date": "2015-05-08"}
```

- `code.jsonl`: public repositories that use the declaration (`tools/sources/catalogue.py`). The locator is `path:line`, the date the last push of the repository.
- `claims.jsonl`: verified claim pairs of videos and posts (`tools/sources/pair_manifest.py`). The locator is `h:mm:ss`, or a line of a post.
- `ocr.jsonl`: names read on screen in streams (`tools/sources/pair_manifest.py`). The locator is `h:mm:ss`.
- `specs.jsonl`: names that a published header or format document defines (`tools/sources/specs.py`). The locator is the name.
- `manual.jsonl`: a citation nobody extracts, added by hand; any other `*.jsonl` file in the folder is read the same way.

`tools/sources/generate_sources.py` writes every `Sources:` line of `stdlib/` from the union of the manifests and nothing else. A comment's line is built from the citations of all declarations that share the comment: the best three, in this order.

1. `spoken`: Jonathan Blow's own talks, streams and posts that state the behaviour.
2. `screen`: the name on screen in his streams.
3. `public`: other public videos and posts.
4. `spec`: a published header or format document that defines the name.
5. `code`: public repositories that use the declaration.

Inside a tier the newest source comes first, then the key, then the location. A source is listed once before any source is listed twice, so a line shows as many different sources as it can.

The result depends only on the manifests: the same manifests give the same files, in whatever order they are read and however often the generator runs. To take a source away, delete its row (or a whole manifest) and run the generator again: exactly its citations go, and a comment left with none loses its `Sources:` line. A `Sources:` line that no manifest produces is removed. `tools/ci/check_stdlib_sources.py` fails when a file differs from what the manifests generate, when a row is out of order, names a declaration that is not public, a key without a heading here, or a location that does not fit its key.

```sh
python3 tools/sources/generate_sources.py            # write the lines
python3 tools/sources/generate_sources.py --check    # list the files that would change
```

The manifests are rebuilt from raw inputs that are not in the repository; the inputs only regenerate them.

## How citations are made

1. `jaic -check -emit_references` lists the library declarations a project uses, as the compiler resolved them. `tools/corpus/stdlib_references.py` runs it over the corpus repositories inside the sandbox ([upstream corpus](../maintainers/tools/upstream-corpus.md#standard-library-references)). Projects that do not check are covered by the text audit (`tools/sources/text_audit.py`, which reads their `.jai` files as text and writes `stdlib-corpus.jsonl` and `vendored-repos.json`).
   A repository marked `text-only` in `inventory/high-risk-review.tsv` of the sources folder (its static scan found build or generator code that would matter only if run) is never checked: the text audit reads its `.jai` files as text. A repository marked `excluded` there (it copies base-library modules, or looks non-public) is kept out of `repos/github` and cited nowhere. Compiler output folders named `.build` are skipped.
2. `tools/sources/catalogue.py` merges both: compiler-resolved uses first, the text audit for the rest. Repositories that vendor standard-library modules are left out. It writes `keys.json`, `code.md` and `citations/code.jsonl` (up to three uses per declaration: non-forks, the most recently pushed, different repositories).
3. `tools/sources/generate_sources.py` writes the doc comment lines from the manifests.

Repositories owned by anyone who opened an issue or pull request on the jacket repository, and repositories that hold a `jacket.toml` or name `jaic` (Jacket's compiler) as a whole word, are never cited. `excluded-owners.tsv` lists them; `python3 tools/sources/exclusions.py --refresh --scan <checkouts>` adds new owners from the issue tracker and new repositories from a folder of checkouts. `allowed-repos.tsv` lists the repositories that use the word `jaic` for something else, with the reason; a scan does not exclude them for it. `tools/sources/exclusions.py` applies these rules in `catalogue.py`.

```sh
python3 tools/sources/catalogue.py --references refs --audit audit --sources "$JACKET_SOURCES"
python3 tools/sources/generate_sources.py
```

## Videos and posts

`tools/sources/media.py` reads the extracted claims (see [the language spec](#language-spec)), gives every video and post that has a claim its key (see [Keys](#keys)), and writes `media-keys.json`, `videos.md` and `posts.md`. A video's date is the one in the claim, else the upload date from `inventory/media-dates.json`. Only the sources with claims are listed; running it again changes nothing but newly filled dates.

```sh
python3 tools/sources/media.py --claims "$JACKET_SOURCES/claims" --sources "$JACKET_SOURCES"
```

## Language spec

`tools/spec/write_spec.py` writes [`docs/spec`](../spec/) from the claims, one page per section of `tools/spec/sections.toml`, in the folder of its group in `tools/spec/index.toml`. It refreshes the video and post catalogue first, hashes each section's claims, and asks the model to rewrite only the sections whose hash changed (`tools/spec/state.json`). The pages are the spec itself, not a copy: a person can edit one, and the next run rewrites it only when its claims change. Every page is checked before it is kept: each sentence ends with one to six citations, each citation falls inside a claim of that section, code comes from the claims, and no source's words are copied. A page that fails is asked again with the problems listed, and keeps its old text if it still fails. A rewrite that states fewer than four fifths of the rules the section had before is a failure too, and a merge must keep three quarters of the draft's rules and cited claims.

Public code is a source of claims. `tools/spec/code_evidence.toml` lists what a line of a pinned repository shows (a result its file prints, or the value jaic gives for the expression as written there, run on a program that imports nothing from the repository); `tools/spec/code_claims.py` checks every entry against the repository's files and writes it as a claim cited `[@owner/repo, path:line]`. The same file feeds `docs/spec/expressions/precedence.md`.

Rules are written from claims extracted from public videos, posts and code. When sources disagree, the newest dated source wins and only the current behaviour is stated. Rules from high-confidence claims are preferred, a medium-confidence claim is used only when nothing better covers the point, and a low-confidence claim is never used alone. A claim that states no checkable behaviour is left out, and so is anything the claims do not support. Module APIs are not described in the spec; they are cited in the standard library's doc comments.

```sh
JACKET_SOURCES=/path/to/sources python3 tools/spec/write_spec.py   # changed sections only
python3 tools/spec/write_spec.py --only defer,using --force        # chosen sections
python3 tools/spec/code_claims.py --repos "$JACKET_SOURCES/repos/github" --out "$JACKET_SOURCES/claims/code" \\
    --page docs/spec/expressions/precedence.md                      # code claims and the precedence page
python3 tools/spec/stats.py --claims "$JACKET_SOURCES/claims" --sources "$JACKET_SOURCES"   # claims per section
```

## Headers and format documents

`tools/sources/specs.py` cites a declaration that a published header defines under the same name: for each declaration of the modules `specs.json` lists, the first header that holds the name outside comments gives one row of `specs.jsonl`. Only headers whose text can be read are used (the macOS SDK; `--sdk` names it), so a row means the name was found there. A name no header defines is not cited.

```sh
python3 tools/sources/specs.py --sdk "$(xcrun --show-sdk-path)"
```

## Citing videos from claim pairs

`tools/sources/pair_manifest.py` writes `claims.jsonl` and `ocr.jsonl` from claims that were paired with a declaration and checked (`pairing/out/verified.jsonl` in the sources folder: one `{claim, declaration, keep, why}` per line; only `keep: true` is used) and from names read on screen (`pairing/out/ocr-pairs.jsonl`, which `ocr_cite_adapt.py` turns into claims). A hit flagged in `pairing/out/ocr-flags.json` never counts, and a hit whose language check reads `cpp?` counts only when its pane scores more Jai than C++. A claim whose source is `ocr` goes to `ocr.jsonl`; the rest go to `claims.jsonl`, as `spoken` when the claim comes from his own talks, streams (the stream archive included) or posts and as `public` otherwise. Videos and posts it cites that are not in the catalogue yet are added to it. Running it again changes nothing, and `--dry-run` only prints what it would do.

```sh
python3 tools/sources/pair_manifest.py --sources "$JACKET_SOURCES" --dry-run
python3 tools/sources/pair_manifest.py --sources "$JACKET_SOURCES"
python3 tools/sources/generate_sources.py
```
