#!/usr/bin/env python3
"""Fetch the JSONTestSuite parsing cases and write them for the Json tests.

They go to `target/json-conformance/`, where `stdlib/Extensions/Json/tests/suite.jai` and `differential.jai` read them.
`tools/portable/build_portable.py data` runs this too.

The suite is nst/JSONTestSuite at the commit `tools/test-data.toml` pins (MIT, kept as `LICENSE`). `cases.txt` has one line per file of its
`test_parsing/` folder: the name without `.json`, then the bytes in hex (`-` for an empty file). Names start with `y_`
(must be accepted), `n_` (must be rejected) or `i_` (the standard leaves it open).

Example: python3 tools/conformance/json/fetch.py
"""
from __future__ import annotations

from pathlib import Path

import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from repo_output import output_dir
from toolkit.test_data import repo_file, tree_files

EXPECTED = 318


def fetch() -> Path:
    """Verify the archive and write `cases.txt` and `LICENSE`; nothing is written again when `cases.txt` is there."""
    target = output_dir("json-conformance")
    cases = target / "cases.txt"
    if cases.exists():
        return target
    files = tree_files("json-test-suite")
    found = {name[: -len(".json")]: data for name, data in files.items() if name.endswith(".json")}
    license_text = repo_file("json-test-suite", "LICENSE")
    if len(found) != EXPECTED:
        raise SystemExit(f"JSONTestSuite: {len(found)} cases, expected {EXPECTED}")
    target.mkdir(parents=True, exist_ok=True)
    (target / "LICENSE").write_bytes(license_text)
    lines = [f"{name} {data.hex() or '-'}\n" for name, data in sorted(found.items())]
    cases.write_text("".join(lines), encoding="ascii", newline="\n")
    return target


if __name__ == "__main__":
    print(fetch())
