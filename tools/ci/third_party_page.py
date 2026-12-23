#!/usr/bin/env python3
"""Write docs/third-party.md for a release archive, with its relative links made absolute.

The page links to other docs pages; those links only resolve inside the repository, so the archive
copy points them at the repository on the web.

    python3 tools/ci/third_party_page.py --output jacket-linux-x64/THIRD_PARTY.md
"""

import argparse
import re
from pathlib import Path, PurePosixPath

import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT

BASE = "https://github.com/matteopolak/jacket/blob/main/"
LINK = re.compile(r"\]\((?!(?:[a-z][a-z0-9+.-]*:|#|/))([^)\s]+)\)", re.IGNORECASE)


def absolute_links(text, folder="docs"):
    """`text` with relative Markdown link targets resolved against `folder` of the repository.

    >>> absolute_links("See [License](license.md) and [up](../LICENSE#x), [web](https://a.b).")
    'See [License](https://github.com/matteopolak/jacket/blob/main/docs/license.md) and [up](https://github.com/matteopolak/jacket/blob/main/LICENSE#x), [web](https://a.b).'
    """

    def resolve(match):
        target, _, fragment = match.group(1).partition("#")
        parts = []
        for part in (PurePosixPath(folder) / target).parts:
            if part == "..":
                parts.pop()
            elif part != ".":
                parts.append(part)
        suffix = "#" + fragment if fragment else ""
        return "](" + BASE + "/".join(parts) + suffix + ")"

    return LINK.sub(resolve, text)


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    page = (ROOT / "docs/third-party.md").read_text(encoding="utf-8")
    args.output.write_text(absolute_links(page), encoding="utf-8")


if __name__ == "__main__":
    main()
