#!/usr/bin/env python3
"""Check that each test of Jai or Jacket behaviour says where its expectations come from (docs/maintainers/tools/testing.md).

Usage: tools/ci/check_test_sources.py

A test in scope has one of two comment lines:

    // Cites: [@tsoding/markut, src/main.jai:40], [@jblow-2015-05-08-replacing-printf-part-3, 1:55:48]
    // Ours: what this tests about jaic, jacket or an Extensions module

`Cites:` names the public sources (docs/sources) that show the behaviour asserted. `Ours:` says the behaviour is
Jacket's own (a tool, a diagnostic, an Extensions API, a representation) and needs no source. Rust test files put the
line in their `//!` header.

In scope: `tests/compiler/**/*.jai` (not helper files under `modules/` or `support/`, nor `*-input.jai`),
`crates/jaic/tests/*.rs` and `stdlib/<Module>/tests/*.jai` of a module that is not under `Extensions` or `internal`.
`tests/spec` is covered by the language reference pages it names.

- Fails when a `Cites:` key has no heading in `docs/sources` or its location does not fit the key.
- Fails when a file in scope has neither line and is not listed in `tests/unsourced.txt`.
- Fails when `tests/unsourced.txt` lists a file that is gone, out of scope or now has a line.
"""
from __future__ import annotations

import re
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from sources.media import locator_problem
from toolkit.repo import ROOT, git_files

from check_stdlib_sources import CITATION, known_keys

BASELINE = "tests/unsourced.txt"
HELPER_DIRS = {"modules", "support", "target"}
CITES = re.compile(r"^\s*(?://[/!]?)\s*Cites:\s*(.*)$")
OURS = re.compile(r"^\s*(?://[/!]?)\s*Ours:\s*\S")


def in_scope(rel: str) -> bool:
    parts = rel.split("/")
    if rel.startswith("tests/compiler/") and rel.endswith(".jai"):
        return not HELPER_DIRS & set(parts) and not rel.endswith("-input.jai")
    if rel.startswith("crates/jaic/tests/") and rel.endswith(".rs"):
        return len(parts) == 4
    if rel.startswith("stdlib/") and rel.endswith(".jai") and len(parts) == 4 and parts[2] == "tests":
        return parts[1] not in {"Extensions", "internal"}
    return False


def lines_of(text: str) -> tuple[list[tuple[int, str]], bool]:
    """(line number, text after `Cites:`) for each citing line, and whether an `Ours:` line exists."""
    cites, ours = [], False
    for number, line in enumerate(text.splitlines(), 1):
        if match := CITES.match(line):
            cites.append((number, match.group(1)))
        elif OURS.match(line):
            ours = True
    return cites, ours


def problems(files: list[str], baseline: list[str], known: set[str], root: Path = ROOT) -> list[str]:
    out, sourced = [], set()
    scope = [f for f in files if in_scope(f)]
    for rel in scope:
        path = root / rel
        if not path.is_file():
            continue
        cites, ours = lines_of(path.read_text(errors="replace", encoding="utf-8"))
        if cites or ours:
            sourced.add(rel)
        for number, rest in cites:
            found = CITATION.findall(rest)
            if not found:
                out.append(f"{rel}:{number}: `Cites:` names no `[@key, location]`")
            for key, locator in found:
                if key not in known:
                    out.append(f"{rel}:{number}: `{key}` has no heading in docs/sources")
                elif why := locator_problem(key, locator):
                    out.append(f"{rel}:{number}: `[@{key}, {locator}]`: {why}")
    listed = set(baseline)
    for rel in scope:
        if rel not in sourced and rel not in listed:
            out.append(f"{rel}: add a `// Cites:` or `// Ours:` line (or list it in {BASELINE})")
    for rel in baseline:
        if rel not in scope:
            out.append(f"{BASELINE}: `{rel}` is gone or not in scope")
        elif rel in sourced:
            out.append(f"{BASELINE}: `{rel}` now has a source line; remove it from the list")
    if baseline != sorted(set(baseline)):
        out.append(f"{BASELINE}: not sorted or has duplicates")
    return out


def main() -> int:
    baseline_path = ROOT / BASELINE
    baseline = [row for row in baseline_path.read_text(encoding="utf-8").splitlines() if row.strip()] if baseline_path.exists() else []
    found = problems(git_files(), baseline, known_keys())
    for problem in found:
        print(problem, file=sys.stderr)
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
