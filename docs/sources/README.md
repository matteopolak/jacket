# Sources

Doc comments of the standard library cite where an API is used or explained. A citation is the last line of a declaration's doc comment:

```jai
// Sources: [@code-112, src/hash.jai:88], [@code-9, lib/x.jai:12]
```

Each `[@key, location]` is a key from this folder and a place inside that source. At most three are listed, preferring repositories that are not forks, the most recently pushed, and different repositories.

## Keys

- `code-N`: public Jai code that uses the API. [`code.md`](code.md) has a `## code-N` entry with the repository URL and the commit; `location` is `path:line` in that repository at that commit.
- `keys.json` maps each source (`<repository URL>@<commit>`) to its key. It only grows: a source keeps its number, new sources get the next one, nothing is renumbered or removed.
- A key cited in a comment must have a `## key` heading in this folder. `tools/ci/check_stdlib_sources.py` checks that and reports the public declarations that have no `Sources:` line yet.

## How citations are made

1. `jaic -check -emit_references` lists the library declarations a project uses, as the compiler resolved them. `tools/corpus/stdlib_references.py` runs it over the corpus and the reference repositories inside the sandbox ([upstream corpus](../tools/upstream-corpus.md#standard-library-references)). Projects that do not check are covered by the text audit.
2. `tools/sources/catalogue.py` merges both: compiler-resolved uses first, the text audit for the rest. Repositories that vendor standard-library modules are left out. It writes `keys.json`, `code.md` and `citations.json` (the chosen citations per declaration).
3. `tools/sources/write_sources.py` copies `citations.json` into the doc comments. Run twice, it changes nothing. It edits only `Sources:` lines and leaves a declaration without a doc comment alone.

```sh
PYTHONPATH=tools python3 tools/sources/catalogue.py --references refs --audit audit --sources "$JACKET_SOURCES"
PYTHONPATH=tools python3 tools/sources/write_sources.py
```
