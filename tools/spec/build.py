#!/usr/bin/env python3
"""Write the language spec as the pages of the docs site (tools/spec/build.py).

    python3 tools/spec/build.py --out target/spec     # the pages `[doc.spec]` of jacket.toml reads
    python3 tools/spec/build.py --check               # only check that the groups, the index and the pages agree

The pages are docs/language grouped as `tools/spec/index.toml` says, with citations as numbered references, the
keyword, directive, operator and symbol indexes, and links from a mention of a keyword or directive to its definition.
`--check` exits with 1 and lists what disagrees; so does a build.

The docs site and the wiki show `docs/language` as a spec: topics grouped into parts, numbered references, indexes of keywords, directives, operators and symbols, and links from a mention to its definition. The pages in `docs/language` stay as `tools/spec/write_spec.py` writes them, citations included. `toolkit/specdoc` builds the published form from them, and both the site and the wiki read that:

```sh
python3 tools/spec/build.py --out target/spec   # the pages `[doc.spec]` of jacket.toml reads
python3 tools/spec/build.py --check             # check only
```
`just docs`, the `docs-pages` workflow and the CI `jacket doc --check` step run the first before `jacket doc`. `tools/wiki/sync.py` calls the same code with `"wiki"` where the site has `"site"`; the two differ only in how a reference number is marked up.

## What a published page has

- The topic's text, with each citation `[@key, place]` replaced where it stands by a number `[1]` that links to the list of references at the page's end. A source and place get one number on a page. A reference is the source's title, author, year and the place (the time in a video, the line of a file), linked to the video at that second, the post, or the code at the catalogued commit. A key the catalogue lacks stops the build with the file and line. The rules are those of `crates/jaic-syntax/src/citations.rs`.
- A breadcrumb after the first paragraph (`Spec › Part › Topic`), and a "See also" list of the other topics of the part and the four indexes, both from the groups.
- Links from the first mention of a keyword or directive in each section, written as inline code, to the section that defines it. A page does not link to itself.
- Every heading has the anchor GitHub gives it; a repeated heading gets `-1`, `-2`.

## `tools/spec/index.toml`

- `[[group]]` makes the parts of the contents page, in order. Every page of `docs/language` is in exactly one.
- `reserved` is every word the language reserves. A page that writes one as inline code must have a `[keywords]` entry.
- `[keywords]`, `[directives]`, `[operators.<Group>]` and `[symbols]` map a term to `page` or `page#Heading` (the heading as written). With only a page, the first section that mentions the term is used. The index shows the first sentence of that section's first paragraph and links the section, so no text is written in this file.
- `not-directives` lists `#` names that pages write but that are not directives.

An entry is valid when its section writes the term as inline code, in a code block, in its heading, or, for a word, in its prose. A symbol is not found inside a longer run of operator characters, so `+` is not `+=`.

## Checks

`python3 tools/spec/build.py --check` and `tools/spec/test_index.py` fail when:

- a page is in no group, in two, or a group names a page that is not there;
- an entry points at a page or heading that does not exist, or at a section that never mentions its term;
- a page uses a reserved word as inline code, or a `#directive` in code, that has no entry;
- a link between the published pages leads to a missing page or anchor.

After a page is renamed or its headings change, the check names the entries to update. A keyword or directive the pages never mention has no definition to link, so it has no entry; `reserved` still lists it.

Tests: `python3 tools/discover_tests.py -s tools/toolkit -p test_specdoc.py`, `-s tools/spec -p test_index.py` and `-s tools/wiki`. The site's part is `crates/jacket/src/doc/view/guide.rs` and the `a_spec_has_...` test of `crates/jacket/tests/doc_theme.rs`.
"""

import argparse
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT
from toolkit.specdoc.citations import CitationError
from toolkit.specdoc.spec import Spec


def write(files: dict[str, str], out: Path) -> None:
    """Write `files` into `out`, which is emptied of the Markdown it holds first."""
    out.mkdir(parents=True, exist_ok=True)
    for old in out.glob("*.md"):
        old.unlink()
    for name, text in files.items():
        (out / name).write_text(text, encoding="utf-8")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--out", type=Path, help="write the pages into this folder")
    parser.add_argument("--check", action="store_true", help="check the groups, the index and the links, and write nothing")
    args = parser.parse_args()
    if not args.out and not args.check:
        parser.error("give --out DIR or --check")
    spec = Spec.load(ROOT)
    try:
        problems = spec.problems()
    except CitationError as error:
        problems = [str(error)]
    if problems:
        print("\n".join(problems), file=sys.stderr)
        return 1
    if args.out:
        files = spec.render("site")
        write(files, args.out)
        print(f"{args.out}: {len(files)} pages")
    return 0


if __name__ == "__main__":
    sys.exit(main())
