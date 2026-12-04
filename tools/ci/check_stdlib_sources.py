#!/usr/bin/env python3
"""Check the `Sources:` lines of the standard library's doc comments (docs/sources/README.md).

Usage: tools/ci/check_stdlib_sources.py

- Fails when a `[@key, ...]` in a `// Sources:` comment line names a key with no `## key` heading in
  `docs/sources/*.md`.
- Fails when the location of a citation does not fit its key: `path:line` for `code-N`, `h:mm:ss` for a video,
  nothing or a line number for a post (`sources.media.locator_problem`).
- Reports, without failing, how many public hand-written names (an overloaded name is one) have no `Sources:` line at the end
  of any of their doc comments (the video citations are still to come, so a gap is not an error yet).

The binary is `$JAIC`, else the built `jaic`, as for `check_stdlib_docs.py`.
"""
from __future__ import annotations

import argparse
import re
import sys
from collections import Counter
from pathlib import Path

from sources import declarations
from sources.media import locator_problem
from sources.write_sources import SOURCES
from toolkit.repo import ROOT

STDLIB = ROOT / "stdlib"
CATALOGUE = ROOT / "docs/sources"
CITATION = re.compile(r"\[@([^\s,\]]+)(?:,\s*([^\]]*?))?\s*\]")
HEADING = re.compile(r"^## (\S+)\s*$", re.M)


def known_keys(catalogue: Path = CATALOGUE) -> set[str]:
    return {m for md in sorted(catalogue.glob("*.md")) for m in HEADING.findall(md.read_text())}


def unknown_keys(files: dict[Path, str], known: set[str], root: Path = ROOT) -> list[str]:
    """`file:line: key` for each citation naming a key with no heading."""
    problems = []
    for path, text in sorted(files.items()):
        for number, line in enumerate(text.splitlines(), 1):
            if "Sources:" not in line or not line.lstrip().startswith("//"):
                continue
            for key, locator in CITATION.findall(line):
                where = f"{path.relative_to(root)}:{number}"
                if key not in known:
                    problems.append(f"{where}: `{key}` has no heading in docs/sources")
                elif (why := locator_problem(key, locator)):
                    problems.append(f"{where}: `[@{key}, {locator}]`: {why}")
    return problems


def stdlib_files() -> dict[Path, str]:
    return {p: p.read_text(errors="replace") for p in sorted(STDLIB.rglob("*.jai"))
            if not {"target", ".git"} & set(p.relative_to(STDLIB).parts)}


def has_sources(lines: list[str], line: int) -> bool:
    """Whether the comment directly above the declaration at one-based `line` ends in a `Sources:` line."""
    return 0 < line <= len(lines) and line >= 2 and bool(SOURCES.match(lines[line - 2]))


def without_sources(rows: list[dict], root: Path = ROOT) -> list[dict]:
    """The public declarations whose docs hold no `Sources:` line (an undocumented one has none)."""
    cache: dict[str, list[str]] = {}
    missing = []
    for row in rows:
        if row["documented"]:
            lines = cache.setdefault(row["docs_file"], (root / row["docs_file"]).read_text(errors="replace").splitlines())
            if has_sources(lines, row["docs_line"]):
                continue
        missing.append(row)
    return missing


def names_without_sources(rows: list[dict], root: Path = ROOT) -> tuple[set[tuple[str, str]], int]:
    """The public names (`(module, symbol)`) none of whose declarations has a `Sources:` line, and how many names
    there are. An overloaded name is one name."""
    per_name = Counter((r["module"], r["symbol"]) for r in rows)
    lacking = Counter((r["module"], r["symbol"]) for r in without_sources(rows, root))
    return {name for name, count in lacking.items() if count == per_name[name]}, len(per_name)


def main() -> int:
    argparse.ArgumentParser(description=__doc__.split("\n")[0]).parse_args()
    problems = unknown_keys(stdlib_files(), known_keys())
    for problem in problems:
        print(problem, file=sys.stderr)
    rows = declarations.public_declarations()
    missing, names = names_without_sources(rows)
    print(f"{len(missing)} of {names} public hand-written stdlib names have no Sources line", file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
