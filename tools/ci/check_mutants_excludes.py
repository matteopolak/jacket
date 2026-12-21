#!/usr/bin/env python3
"""Fail when an `exclude_re` pattern of .cargo/mutants.toml that names a file or a function no longer matches any mutant.

Usage: tools/ci/check_mutants_excludes.py [--file GLOB]...

A pattern that pins a position (`casts\\.rs:73:17`) stops matching when an edit moves the line, and the mutant it
excluded then counts as a survivor again without anyone noticing. This lists the mutants of the files the
mutants workflow covers (its default scope) with no exclusions (`cargo mutants --list` with a copy of the configuration that has no
`exclude_re`) and requires every pattern to match at least one of them. Needs cargo-mutants.
"""

import argparse
import re
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT

CONFIG = ROOT / ".cargo" / "mutants.toml"
# The default scope of .github/workflows/mutants.yml.
DEFAULT_FILES = [
    "crates/jaic/src/sema/calls/**/*.rs",
    "crates/jaic/src/sema/convert/**/*.rs",
    "crates/jaic/src/sema/convert.rs",
    "crates/jaic/src/ide/interval.rs",
    "crates/jaic/src/types.rs",
    "crates/jaic/src/interp/arith.rs",
    "crates/jaic-syntax/src/parser/**/*.rs",
]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--file", action="append", default=None, help="a --file glob to list (default: the workflow's scope)")
    args = parser.parse_args()
    config = tomllib.loads(CONFIG.read_text(encoding="utf-8"))
    # The patterns for `Debug` and `Display` impls guard against mutants of messages and may match none.
    patterns = [p for p in config.get("exclude_re", []) if "\\.rs" in p or "in Compiler::" in p]
    with tempfile.TemporaryDirectory() as tmp:
        bare = Path(tmp) / "mutants.toml"
        bare.write_text("".join(f"{key} = {value!r}\n" for key, value in config.items() if key != "exclude_re" and isinstance(value, (int, str))), encoding="utf-8")
        command = ["cargo", "mutants", "--list", "--config", str(bare), "-p", "jaic", "-p", "jaic-syntax"]
        for glob in args.file or DEFAULT_FILES:
            command += ["--file", glob]
        listed = subprocess.run(command, cwd=ROOT, capture_output=True, text=True, encoding="utf-8")
    if listed.returncode:
        print(listed.stderr, file=sys.stderr)
        return 2
    mutants = listed.stdout.splitlines()
    missing = [p for p in patterns if not any(re.search(p, line) for line in mutants)]
    for pattern in missing:
        print(f".cargo/mutants.toml: exclude_re {pattern!r} matches no mutant; re-anchor it or remove it", file=sys.stderr)
    return 1 if missing else 0


if __name__ == "__main__":
    sys.exit(main())
