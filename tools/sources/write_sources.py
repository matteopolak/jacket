#!/usr/bin/env python3
"""Write each cited public standard-library declaration's `Sources:` line into its doc comment.

    PYTHONPATH=tools python3 tools/sources/write_sources.py            # write
    PYTHONPATH=tools python3 tools/sources/write_sources.py --check    # list what would change, exit 1 if any

The last line of the doc comment of a declaration with citations (docs/sources/citations.json) is

    // Sources: [@tsoding/markut, src/main.jai:40], [@focus-editor/focus, src/hash.jai:88]

at most three, as chosen by `catalogue.py`. A line already there is replaced, so running it again
changes nothing. Only `Sources:` comment lines are touched, never code, and a declaration with no doc
comment is left alone (writing one would turn an undocumented declaration into a documented one). Where
an alias has no comment of its own, the line goes to the declaration it names, as the docs do
(`jaic -doc_gaps` says where). Several declarations sharing one doc comment share the line.
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from collections import defaultdict
from pathlib import Path

from sources import declarations
from toolkit.repo import ROOT

LIMIT = 3
SOURCES = re.compile(r"^\s*//\s*Sources:\s*\[@")


def sources_line(cites: list[dict]) -> str:
    return "// Sources: " + ", ".join(f"[@{c['key']}, {c['path']}:{c['line']}]" for c in cites)


def sites(rows: list[dict], citations: dict[str, list[dict]]) -> dict[tuple[str, int], list[dict]]:
    """The citations to write at each (file, line) where a declaration's docs are: the declarations
    that share a site pool theirs, one per repository, the first three."""
    found: dict[tuple[str, int], list[dict]] = defaultdict(list)
    for row in sorted(rows, key=lambda r: (r["module"], r["symbol"], r["file"], r["line"])):
        cites = citations.get(f"{row['module']}:{row['symbol']}")
        if cites and row["documented"]:
            site = (row["docs_file"], row["docs_line"])
            have = {c["key"] for c in found[site]}
            found[site].extend(c for c in cites if c["key"] not in have)
    return {site: cites[:LIMIT] for site, cites in found.items()}


def apply(lines: list[str], edits: dict[int, str]) -> tuple[list[str], dict[str, int]]:
    """`lines` (with their line endings) with the `Sources:` line of each edit set: `edits` maps the
    one-based line of a declaration to the line text. Edits go from the bottom up, so line numbers hold."""
    done = {"added": 0, "updated": 0, "same": 0, "skipped": 0}
    lines = list(lines)
    for number in sorted(edits, reverse=True):
        at = number - 1
        if at >= len(lines) or lines[at].lstrip().startswith("//"):
            done["skipped"] += 1
            continue
        last = at - 1
        if last < 0 or not lines[last].lstrip().startswith("//"):
            done["skipped"] += 1
            continue
        indent = lines[at][: len(lines[at]) - len(lines[at].lstrip())]
        ending = "\r\n" if lines[at].endswith("\r\n") else "\n"
        text = indent + edits[number] + ending
        if SOURCES.match(lines[last]):
            if lines[last] == text:
                done["same"] += 1
            else:
                lines[last] = text
                done["updated"] += 1
        else:
            lines.insert(at, text)
            done["added"] += 1
    return lines, done


def run(rows: list[dict], citations: dict[str, list[dict]], root: Path, write: bool) -> dict[str, int]:
    by_file: dict[str, dict[int, str]] = defaultdict(dict)
    for (file, line), cites in sites(rows, citations).items():
        by_file[file][line] = sources_line(cites)
    totals = {"added": 0, "updated": 0, "same": 0, "skipped": 0, "files": 0}
    for file, edits in sorted(by_file.items()):
        path = root / file
        before = path.read_text(encoding="utf-8").splitlines(keepends=True)
        after, done = apply(before, edits)
        for k, v in done.items():
            totals[k] += v
        if after != before:
            totals["files"] += 1
            if write:
                path.write_text("".join(after), encoding="utf-8", newline="")
    return totals


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--check", action="store_true", help="change nothing; exit 1 when a file would change")
    ap.add_argument("--citations", type=Path, default=ROOT / "docs/sources/citations.json")
    args = ap.parse_args()
    citations = json.loads(args.citations.read_text())
    totals = run(declarations.public_declarations(), citations, ROOT, write=not args.check)
    print(f"{totals['added']} lines added, {totals['updated']} updated, {totals['same']} unchanged, "
          f"{totals['skipped']} skipped (no doc comment); {totals['files']} files", file=sys.stderr)
    return 1 if args.check and totals["files"] else 0


if __name__ == "__main__":
    sys.exit(main())
