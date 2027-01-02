#!/usr/bin/env python3
"""Publish the language spec as the pages of the docs site and the wiki (tools/spec/build.py).

    python3 tools/spec/build.py --out target/spec     # the pages `[doc.spec]` of jacket.toml reads
    python3 tools/spec/build.py --check               # only check that the pages, the groups and the index agree
    python3 tools/spec/build.py --write               # remake docs/spec/README.md and the four index pages

The spec is `docs/spec/<group>/<topic>.md`, one folder per part of `tools/spec/index.toml`. The topics are the only
place a rule is written. `docs/spec/README.md` (the contents) and `docs/spec/index-{keywords,directives,operators,
symbols}.md` list what the topics define; `--write` remakes them, and `--check` and `--out` fail when they are out of date.
Publishing a topic adds what it implies: a breadcrumb and "See also", links from a mention of a keyword or directive
to its definition, and each `[n]` of the text as a link to its entry in a list of references. `tools/wiki/sync.py` calls the same code
with `"wiki"` where the site has `"site"`; the two differ only in how a reference number is marked up. `just docs`,
the `docs-pages` workflow and the CI `jacket doc --check` step run the first command before `jacket doc`.

## A page

```markdown
# defer

The `defer` statement and when deferred code runs.

## Syntax

The `defer` keyword is followed by one statement.[1][2]

[1]: @jblow-stream-2019-01-29-big-structural-change-again-compiler-uh 0:43:31
[2]: @jblow-2016-03-04-demo-code-modification 0:28:17
```

- The title, then one sentence that says what the page covers (the contents page shows it), then `##` sections.
- A rule ends with `[n]` for each public source it comes from, directly after its full stop. The lines at the end of
  the page say what each number is: `[n]: @key place`. `key` is a heading of `docs/sources/*.md`; `place` is the time
  in a video (`h:mm:ss`), a line of a file or a post, or nothing. Numbers run in order of first appearance and one
  source and place has one number, so a reader meets `[1]`, `[2]`, `[3]` in that order. A page that cites nothing has
  no list.
- A published reference reads as the source's title, author, year and place, linked to the video at that second, the
  post, or the code at the catalogued commit (the rules of `crates/jaic-syntax/src/citations.rs`).
- The pages describe the language. What `jaic` adds to it or does differently is in `docs/spec/extensions`, the only pages
  that may name `jaic`; the page a topic extends links to it from its last section, "Extensions".
- A link out of the spec is relative to the page's folder (`../../extensions/x.md`) and is rewritten to its file on
  GitHub on the site. Every heading has the anchor GitHub gives it; a repeated heading gets `-1`, `-2`.
- The pages are edited by hand. `tools/spec/write_spec.py` drafts sections from the extracted claims to take rules from;
  the model writes `[@key, place]` after each sentence and the drafts are stored in the numbered form. `tools/spec/check.py` checks either against the claims.

## `tools/spec/index.toml`

- `[[group]]` makes the parts of the contents page, in order: its folder (`dir`), its `title` and its `pages`. Every
  page of `docs/spec` is in exactly one group, in that group's folder, and a page name is unique across the groups.
- `reserved` is every word the language reserves. A page that writes one as inline code must have a `[keywords]` entry.
- `[keywords]`, `[directives]`, `[operators.<Group>]` and `[symbols]` map a term to `page` or `page#Heading` (the heading as written). With only a page, the first section that mentions the term is used. The index shows the first sentence of that section's first paragraph and links the section, so no text is written in this file.
- `not-directives` lists `#` names that pages write but that are not directives.
- `not-operators` lists operator-like names (`++`) that pages write only to say the language does not have them. Any
  other inline code span made of operator characters must have an `[operators]` or `[symbols]` entry.

An entry is valid when its section writes the term as inline code, in a code block, in its heading, or, for a word, in its prose. A symbol is not found inside a longer run of operator characters, so `+` is not `+=`.

## Checks

`python3 tools/spec/build.py --check` and `tools/spec/test_index.py` fail when:

- `docs/spec/README.md` or an index page is missing or out of date;
- a page is in no group, in two, in the wrong folder, or a group names a page that is not there;
- a `[n]` has no line at the end of the page, a line is never used, numbers are out of order or repeated, or a key is not in the source catalogue (the file and line are named);
- an entry points at a page or heading that does not exist, or at a section that never mentions its term;
- a page uses a reserved word as inline code, a `#directive` in code, or an operator-like span, that has no entry;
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
from toolkit.specdoc.spec import SPEC_DIR, Spec


def write(files: dict[str, str], out: Path) -> None:
    """Write `files` (by path) into `out`, which is emptied of the Markdown it holds first."""
    out.mkdir(parents=True, exist_ok=True)
    for old in out.rglob("*.md"):
        old.unlink()
    for name, text in files.items():
        (out / name).parent.mkdir(parents=True, exist_ok=True)
        (out / name).write_text(text, encoding="utf-8")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--out", type=Path, help="write the pages into this folder")
    parser.add_argument("--check", action="store_true", help="check the groups, the index and the links, and write nothing")
    parser.add_argument("--write", action="store_true", help="write docs/spec/README.md and the index pages")
    args = parser.parse_args()
    if not args.out and not args.check and not args.write:
        parser.error("give --out DIR, --check or --write")
    spec = Spec.load(ROOT)
    try:
        problems = spec.problems()
    except CitationError as error:
        problems = [str(error)]
    if args.write and not problems:
        for name, text in spec.generated().items():
            (ROOT / SPEC_DIR / name).write_text(text, encoding="utf-8")
        print(f"{SPEC_DIR}: {len(spec.generated())} pages written")
    elif not problems:
        problems = spec.stale(ROOT / SPEC_DIR)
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
