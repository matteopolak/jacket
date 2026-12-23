#!/usr/bin/env python3
"""Fail when an entry of `run_miri.py`'s skip list names no test in its crate's sources.

`run_miri.py --check` asks the test binary, which takes a nightly toolchain and runs only in the nightly job; this
reads the sources, so a renamed or moved test fails in the ordinary repository checks.
"""

import re
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT

import run_miri


def module_files(src: Path, modules: list[str]) -> list[tuple[Path, list[str]]]:
    """The files that may hold `modules`, each with the modules that must be declared inside it."""
    found = []
    for depth in range(len(modules), -1, -1):
        base = src.joinpath(*modules[:depth])
        candidates = [base / "mod.rs", base.with_suffix(".rs")] if depth else [src / "lib.rs"]
        found += [(path, modules[depth:]) for path in candidates if path.is_file()]
        if found:
            return found
    return found


def holds(path: Path, modules: list[str], test: str) -> bool:
    """Whether the file at `path` declares `modules`, each inside the one before, and then the test."""
    text = path.read_text(encoding="utf-8")
    for at, module in enumerate(modules):
        # A module in a file the usual layout does not give: `#[path = "file.rs"] mod name;`.
        moved = re.search(rf'#\[path = "([^"]+)"\]\s*(?:pub(?:\([^)]*\))?\s+)?mod {module};', text)
        if moved:
            return holds(path.parent / moved[1], modules[at + 1:], test)
        if not re.search(rf"\bmod\s+{module}\b", text):
            return False
    return not test or re.search(rf"\bfn\s+{test}", text) is not None


def named(src: Path, name: str) -> bool:
    """Whether `name`, a test's path or a module's followed by `::`, is in the crate whose sources are `src`."""
    *modules, test = name.split("::")
    return any(holds(path, inline, test) for path, inline in module_files(src, modules))


def sources(crate: str) -> Path:
    for manifest in sorted(ROOT.glob("crates/*/Cargo.toml")):
        if re.search(rf'^name\s*=\s*"{crate}"$', manifest.read_text(encoding="utf-8"), re.MULTILINE):
            return manifest.parent / "src"
    raise SystemExit(f"{crate}: no crate of that name under crates/")


def problems() -> list[str]:
    return [
        f"tools/ci/run_miri.py: {crate}: {name}: matches no test"
        for crate, entries in run_miri.SKIP.items()
        for src in [sources(crate)]
        for name in entries
        if not named(src, name)
    ]


def main() -> int:
    found = problems()
    for line in found:
        print(line, file=sys.stderr)
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
