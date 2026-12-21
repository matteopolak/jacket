#!/usr/bin/env python3
"""Write the language spec as the pages of the docs site (docs/maintainers/tools/spec-pages.md).

    python3 tools/spec/build.py --out target/spec     # the pages `[doc.spec]` of jacket.toml reads
    python3 tools/spec/build.py --check               # only check that the groups, the index and the pages agree

The pages are docs/language grouped as `tools/spec/index.toml` says, with citations as numbered references, the
keyword, directive, operator and symbol indexes, and links from a mention of a keyword or directive to its definition.
`--check` exits with 1 and lists what disagrees; so does a build.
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
