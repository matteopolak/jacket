#!/usr/bin/env python3
"""Write every `Sources:` line of the standard library from the citation manifests.

    python3 tools/sources/generate_sources.py            # write
    python3 tools/sources/generate_sources.py --check    # list what would change, exit 1 if any

The last line of the doc comment of a public declaration is

    // Sources: [@jblow-2015-05-08-replacing-printf-part-3, 1:55:48], [@tsoding/markut, src/main.jai:40]

and it is generated from the union of the manifests in `docs/sources/citations/` (`citations.py`): the citations of
all declarations that share the comment, the best `citations.LIMIT` of them, most important first. Nothing that is
in the file already is read: a line is replaced by the generated one, a comment whose declarations have no citation
loses its line, and a `Sources:` line that is not the last line of the comment of a public declaration is removed.
The same manifests give the same files, whatever order they are read in and however often this runs. Deleting a
manifest, or a row of one, and running this again takes exactly its citations away.

A declaration with no doc comment is left alone: a `Sources:` line would make it look documented. Several
declarations that share one doc comment share the line.
"""
from __future__ import annotations

import argparse
import re
import sys
from collections import defaultdict
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from sources import citations as cs
from sources import declarations, exclusions
from sources.media import locator_problem
from toolkit.repo import ROOT

SOURCES = re.compile(r"^\s*//\s*Sources:\s*\[@")
STDLIB = ROOT / "stdlib"


def declaration_id(row: dict) -> str:
    return f"{row['module']}.{row['symbol']}"


def sites(rows: list[dict]) -> dict[tuple[str, int], list[str]]:
    """The declaration ids (`Module.symbol`) that share the doc comment at each `(file, line)` where docs are."""
    found: dict[tuple[str, int], set[str]] = defaultdict(set)
    for row in rows:
        if row["documented"]:
            found[(row["docs_file"], row["docs_line"])].add(declaration_id(row))
    return {site: sorted(names) for site, names in found.items()}


def wanted_lines(rows: list[dict], cites: list[cs.Cite]) -> dict[str, dict[int, str | None]]:
    """For each file, the generated line at each one-based declaration line with a doc comment: the text, or None when
    no manifest cites any declaration of that comment."""
    by_declaration: dict[str, list[cs.Cite]] = defaultdict(list)
    for cite in cites:
        by_declaration[cite.declaration].append(cite)
    out: dict[str, dict[int, str | None]] = defaultdict(dict)
    for (file, line), names in sorted(sites(rows).items()):
        pool = [c for name in names for c in by_declaration.get(name, [])]
        out[file][line] = cs.sources_line(cs.choose(pool)) if pool else None
    return out


def rewrite(lines: list[str], wanted: dict[int, str | None]) -> tuple[list[str], dict[str, int]]:
    """`lines` (with their line endings) with the `Sources:` lines set from `wanted`, which maps the one-based line
    of a declaration to the line text, or None for no line. A `Sources:` line that is not directly above one of
    those declarations is removed."""
    done = {"added": 0, "updated": 0, "removed": 0, "same": 0, "skipped": 0}
    replace: dict[int, str] = {}
    delete: set[int] = set()
    insert: dict[int, str] = {}
    owned: set[int] = set()
    for number, text in wanted.items():
        at, last = number - 1, number - 2
        if at >= len(lines) or last < 0 or lines[at].lstrip().startswith("//") or not lines[last].lstrip().startswith("//"):
            done["skipped"] += 1
            continue
        owned.add(last)
        present = bool(SOURCES.match(lines[last]))
        indent = lines[at][: len(lines[at]) - len(lines[at].lstrip())]
        ending = "\r\n" if lines[at].endswith("\r\n") else "\n"
        line = None if text is None else indent + text + ending
        if line is None:
            if present:
                delete.add(last)
        elif not present:
            insert[at] = line
            done["added"] += 1
        elif lines[last] == line:
            done["same"] += 1
        else:
            replace[last] = line
            done["updated"] += 1
    delete |= {i for i, line in enumerate(lines) if SOURCES.match(line) and i not in owned}
    done["removed"] = len(delete)
    out: list[str] = []
    for index, line in enumerate(lines):
        if index in delete:
            continue
        if index in insert:
            out.append(insert[index])
        out.append(replace.get(index, line))
    return out, done


def run(rows: list[dict], cites: list[cs.Cite], root: Path, write: bool, files=None) -> dict[str, int]:
    """Generate the lines of every file of `rows` (and of `files`, relative to `root`, which may hold stray lines);
    returns how many lines were added, updated, removed or left as they were, and how many files change."""
    wanted = wanted_lines(rows, cites)
    totals = {"added": 0, "updated": 0, "removed": 0, "same": 0, "skipped": 0, "files": 0}
    for file in sorted(set(wanted) | set(files or ())):
        path = root / file
        before = path.read_text(encoding="utf-8").splitlines(keepends=True)
        after, done = rewrite(before, wanted.get(file, {}))
        for name, count in done.items():
            totals[name] += count
        if after != before:
            totals["files"] += 1
            if write:
                path.write_text("".join(after), encoding="utf-8", newline="")
    return totals


def stale_files(rows: list[dict], cites: list[cs.Cite], root: Path, files=None) -> list[str]:
    """The files whose `Sources:` lines differ from what the manifests generate."""
    wanted = wanted_lines(rows, cites)
    stale = []
    for file in sorted(set(wanted) | set(files or ())):
        before = (root / file).read_text(encoding="utf-8").splitlines(keepends=True)
        if rewrite(before, wanted.get(file, {}))[0] != before:
            stale.append(file)
    return stale


def unknown_declarations(rows: list[dict], cites: list[cs.Cite]) -> list[str]:
    """The declarations of `cites` that are not public declarations of the library."""
    public = {declaration_id(row) for row in rows}
    return sorted({c.declaration for c in cites} - public)


def exclusion_problems(cites: list[cs.Cite]) -> list[str]:
    """The citations of a repository whose owner used jacket or that holds a `jacket.toml`."""
    return exclusions.citation_problems(cites, exclusions.Exclusions(exclusions.load_owners()))


def manifest_problems(rows: list[dict], cites: list[cs.Cite], known_keys: set[str]) -> list[str]:
    """What is wrong with the rows of the manifests: a declaration that is not public, a key without a heading in the
    catalogue, a locator that does not fit its key, a repository that is not a source (`exclusions.py`)."""
    problems = [f"{name}: not a public declaration" for name in unknown_declarations(rows, cites)]
    problems += exclusion_problems(cites)
    for cite in sorted(set(cites)):
        if cite.key not in known_keys:
            problems.append(f"{cite.declaration}: `{cite.key}` has no heading in docs/sources")
        elif (why := locator_problem(cite.key, cite.locator)):
            problems.append(f"{cite.declaration}: `[@{cite.key}, {cite.locator}]`: {why}")
    return problems


def stdlib_files(root: Path = ROOT) -> list[str]:
    """Every `.jai` file of the library, relative to `root`: any of them may hold a stray `Sources:` line."""
    base = root / "stdlib"
    return sorted(p.relative_to(root).as_posix() for p in base.rglob("*.jai")
                  if not {"target", ".git"} & set(p.relative_to(base).parts))


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--check", action="store_true", help="change nothing; exit 1 when a file would change")
    ap.add_argument("--citations", type=Path, default=cs.DIRECTORY, help="the folder of manifests")
    args = ap.parse_args()
    cites = cs.load(args.citations)
    if problems := exclusion_problems(cites):
        print("\n".join(problems), file=sys.stderr)
        return 1
    totals = run(declarations.public_declarations(), cites, ROOT, write=not args.check, files=stdlib_files())
    print(f"{totals['added']} lines added, {totals['updated']} updated, {totals['removed']} removed, {totals['same']} unchanged "
          f"({totals['skipped']} skipped); {totals['files']} files", file=sys.stderr)
    return 1 if args.check and totals["files"] else 0


if __name__ == "__main__":
    sys.exit(main())
