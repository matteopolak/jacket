#!/usr/bin/env python3
"""Check the `Sources:` lines of the standard library's doc comments (docs/sources/README.md).

Usage: tools/ci/check_stdlib_sources.py [--require-sources]

- Fails when a `[@key, ...]` in a `// Sources:` comment line names a key with no `## key` heading in
  `docs/sources/*.md`.
- Fails when a `[@key` in a page under `docs/language/reference` names a key with no heading there.
- Fails when the `Sources:` lines of `stdlib/` differ from what `tools/sources/generate_sources.py` writes from the
  manifests in `docs/sources/citations/`, or when a manifest has a row that is not sorted, names a declaration that
  is not public, a key with no heading or a location that does not fit the key. Run the generator to fix the files.
- Reports how many public hand-written names (an overloaded name is one) have no `Sources:` line at the end of any of
  their doc comments. With `--require-sources` it lists each such name as `Module.symbol` and fails. A name nobody
  cites is moved under `stdlib/internal` or deleted. `stdlib/Extensions` and generated bindings are not checked.
- A module whose names come from a published header or format document says so once, in the comment block at the top
  of its `module.jai`: `// Format sources: [@spec-key], [@spec-key]`. Its constants, structs, enums and aliases then
  count as sourced; its procedures and variables still need their own `Sources:` line.

The binary is `$JAIC`, else the built `jaic`, as for `check_stdlib_docs.py`.
"""
from __future__ import annotations

import argparse
import re
import sys
from collections import Counter
from pathlib import Path

from sources import citations as manifests
from sources import media
from sources import declarations, generate_sources
from sources.generate_sources import SOURCES
from sources.media import locator_problem
from toolkit.repo import ROOT

STDLIB = ROOT / "stdlib"
CATALOGUE = ROOT / "docs/sources"
REFERENCE = ROOT / "docs/language/reference"
CITATION = re.compile(r"\[@([^\s,\]]+)(?:,\s*([^\]]*?))?\s*\]")
HEADING = re.compile(r"^## (\S+)\s*$", re.M)
FORMAT_SOURCES = re.compile(r"^//\s*Format sources:\s*(.*)$")
# What a `Format sources:` line covers: declarations that a header or format document defines.
FORMAT_KINDS = {"constant", "struct", "enum", "alias", "type"}


def known_keys(catalogue: Path = CATALOGUE) -> set[str]:
    return {m for md in sorted(catalogue.glob("*.md")) for m in HEADING.findall(md.read_text())}


def unknown_keys(files: dict[Path, str], known: set[str], root: Path = ROOT) -> list[str]:
    """`file:line: key` for each citation naming a key with no heading."""
    problems = []
    for path, text in sorted(files.items()):
        for number, line in enumerate(text.splitlines(), 1):
            if ("Sources:" not in line and "Format sources:" not in line) or not line.lstrip().startswith("//"):
                continue
            module_line = "Format sources:" in line
            for key, locator in CITATION.findall(line):
                where = f"{path.relative_to(root)}:{number}"
                if key not in known:
                    problems.append(f"{where}: `{key}` has no heading in docs/sources")
                elif not module_line and (why := locator_problem(key, locator)):
                    problems.append(f"{where}: `[@{key}, {locator}]`: {why}")
    return problems


def reference_problems(pages: Path, known: set[str], root: Path = ROOT) -> list[str]:
    """`page:line: key` for each citation in a page of the language reference that names a key with no heading."""
    problems = []
    for page in sorted(pages.rglob("*.md")):
        for number, line in enumerate(page.read_text().splitlines(), 1):
            problems += [f"{page.relative_to(root)}:{number}: `{key}` has no heading in docs/sources"
                         for key in dict.fromkeys(media.CITED.findall(line)) if key not in known]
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


def format_sources(module: str, root: Path = ROOT) -> list[str]:
    """The keys of the `// Format sources:` line in the comment block at the top of the module's `module.jai`."""
    try:
        lines = (root / "stdlib" / module / "module.jai").read_text(errors="replace").splitlines()
    except OSError:
        return []
    keys: list[str] = []
    for line in lines:
        if not line.startswith("//"):
            break
        if (found := FORMAT_SOURCES.match(line)):
            keys += [key for key, _ in CITATION.findall(found.group(1))]
    return keys


def names_without_sources(rows: list[dict], root: Path = ROOT) -> tuple[set[tuple[str, str]], int]:
    """The public names (`(module, symbol)`) none of whose declarations has a `Sources:` line, and how many names
    there are. An overloaded name is one name. A constant, struct, enum or alias of a module with a `Format sources:`
    line is sourced by it."""
    formats: dict[str, bool] = {}
    per_name = Counter((r["module"], r["symbol"]) for r in rows)
    lacking = Counter()
    for r in without_sources(rows, root):
        if r.get("kind") in FORMAT_KINDS and formats.setdefault(r["module"], bool(format_sources(r["module"], root))):
            continue
        lacking[(r["module"], r["symbol"])] += 1
    return {name for name, count in lacking.items() if count == per_name[name]}, len(per_name)


def uncited_problems(rows: list[dict], root: Path = ROOT) -> list[str]:
    """`Module.symbol: no Sources line` for each public name none of whose doc comments ends in a `Sources:` line."""
    missing, _ = names_without_sources(rows, root)
    return [f"{module}.{symbol}: no Sources line" for module, symbol in sorted(missing)]


def manifest_problems(rows: list[dict], directory: Path = manifests.DIRECTORY, known: set[str] | None = None) -> list[str]:
    """What is wrong with the manifests of `directory`: a row that is not in the canonical form, a declaration that is
    not public, a key with no heading in the catalogue, a location that does not fit its key."""
    known = known_keys() if known is None else known
    problems, cites = [], []
    for path in manifests.manifests(directory):
        text = path.read_text(encoding="utf-8")
        try:
            problems += manifests.noncanonical(path.name, text)
            cites += manifests.parse(text, path.name)
        except ValueError as error:
            problems.append(str(error))
    return problems + generate_sources.manifest_problems(rows, cites, known)


def stale_problems(rows: list[dict], cites: list[manifests.Cite], root: Path = ROOT) -> list[str]:
    """`file: ...` for each library file whose `Sources:` lines differ from what the manifests generate."""
    return [f"{file}: `Sources:` lines differ from the manifests; run tools/sources/generate_sources.py"
            for file in generate_sources.stale_files(rows, cites, root, generate_sources.stdlib_files(root))]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--require-sources", action="store_true", help="fail when a public name has no Sources line")
    args = parser.parse_args()
    problems = unknown_keys(stdlib_files(), known_keys()) + reference_problems(REFERENCE, known_keys())
    rows = declarations.public_declarations()
    problems += manifest_problems(rows) + stale_problems(rows, manifests.load())
    for problem in problems:
        print(problem, file=sys.stderr)
    uncited = uncited_problems(rows)
    if args.require_sources:
        for problem in uncited:
            print(problem, file=sys.stderr)
    _, names = names_without_sources(rows)
    print(f"{len(uncited)} of {names} public hand-written stdlib names have no Sources line"
          + ("" if args.require_sources else " (not enforced; pass --require-sources)"), file=sys.stderr)
    return 1 if problems or (args.require_sources and uncited) else 0


if __name__ == "__main__":
    sys.exit(main())
