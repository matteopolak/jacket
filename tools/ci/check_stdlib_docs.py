#!/usr/bin/env python3
"""Fail when a public standard-library declaration has no doc comment.

Usage: tools/ci/check_stdlib_docs.py [--update] [--report [--examples] [--top N] [--module NAME]]

`jaic -doc_gaps DIR` lists the public procedures, structs, enums, aliases, `#type` aliases, constants, variables,
module parameters and the module itself of one library with whether each has docs and an example (public: not under `#scope_file` or `#scope_module`;
files a module `#load`s count, `internal/` modules it only imports and `bench/` programs do not; an alias of a documented
declaration is documented). This script runs it over every module of `stdlib/` and compares the
undocumented ones with `tools/ci/undocumented_stdlib.txt` (`Module.symbol`, or `Module` for the module's
own docs). The list only shrinks:

- a new undocumented public declaration fails the check (write the doc comment);
- a listed one that is now documented, or no longer exists, fails until it is removed (`--update`).

Only the procedures, structs, enums, aliases, module parameters and modules are required to have docs; `--report` lists the constants,
variables and `#type` aliases without docs too. `--report` prints the gaps, worst module first (`--examples`: count the missing examples too).
`--update` rewrites the list from the tree; review its diff, a new line is a declaration added without docs.

It also fails on code indented by four spaces in a comment (outside `tests/`, `bench/`, `examples/`
and `fuzz/`): docs use ``` fences, so the code is highlighted and examples can be run.

The binary is `$JAIC`, else the `jaic` that cargo builds (brought up to date on each run).
"""

import argparse
import os
import subprocess
import sys
from pathlib import Path
sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT, cargo_binary, stdlib_env

STDLIB = ROOT / "stdlib"
ALLOWLIST = ROOT / "tools/ci/undocumented_stdlib.txt"
# Folders of the standard library that are not modules anyone imports (`bench/` ones also hold
# programs, whose declarations `gaps_of` leaves out).
SKIP_PARTS = {"internal", "tests", "target", "bench"}
# The kinds of declaration CI requires docs for. Constants, variables and `#type` aliases are
# listed by `jaic -doc_gaps` and reported, but a table of format constants does not each need a comment.
REQUIRED_KINDS = {"module", "procedure", "struct", "enum", "alias", "parameter"}


def jaic_binary() -> Path:
    given = os.environ.get("JAIC")
    if given:
        return Path(given)
    # Always build: an older `jaic` in the target folder lists fewer declarations, and the files generated
    # from the listing then differ. Cargo does nothing when the binary is current.
    subprocess.run(["cargo", "build", "--locked", "-q", "-p", "jaic-cli"], cwd=ROOT, check=True)
    return cargo_binary("jaic")


def modules() -> list[Path]:
    """The public modules of the standard library: folders with a `module.jai`, as paths relative to `stdlib/`."""
    found = []
    for entry in sorted(STDLIB.rglob("module.jai")):
        relative = entry.parent.relative_to(STDLIB)
        if any(p.startswith(".") or p in SKIP_PARTS for p in relative.parts) or not relative.parts:
            continue
        found.append(relative)
    return found


def relative(file: str, root: Path) -> str:
    try:
        return str(Path(file).relative_to(root))
    except ValueError:
        return file


def parse(output: str, root: Path) -> list[dict]:
    """The records of `jaic -doc_gaps` as dicts, with files relative to `root`. `docs_file` and
    `docs_line` name the declaration whose comment holds the docs."""
    rows = []
    for line in output.splitlines():
        file, number, kind, symbol, doc, example, docs_file, docs_line = line.split("\t")
        rows.append(
            {"file": relative(file, root), "line": int(number), "kind": kind, "symbol": symbol,
             "documented": doc == "1", "example": example == "1",
             "docs_file": relative(docs_file, root), "docs_line": int(docs_line)}
        )
    return rows


def in_bench(file: str, module: Path) -> bool:
    """Whether `file` is below a `bench/` folder of `module`: benchmark programs, not API."""
    try:
        below = Path(file).relative_to("stdlib" / module)
    except ValueError:
        return False
    return "bench" in below.parts[:-1]


def gaps_of(binary: Path, module: Path) -> list[dict]:
    done = subprocess.run([str(binary), "-doc_gaps", str(STDLIB / module)], cwd=ROOT, env=stdlib_env(),
                          capture_output=True, text=True, encoding="utf-8")
    if done.returncode:
        raise SystemExit(f"jaic -doc_gaps {module} failed: {done.stderr.strip()}")
    return [row for row in parse(done.stdout, ROOT) if not in_bench(row["file"], module)]


def key(module: Path, row: dict) -> str:
    name = module.as_posix()
    return f"{name}.{row['symbol']}" if row["symbol"] else name


def collect() -> dict[Path, list[dict]]:
    binary = jaic_binary()
    return {module: gaps_of(binary, module) for module in modules()}


def undocumented(everything: dict[Path, list[dict]]) -> set[str]:
    return {key(m, r) for m, rows in everything.items() for r in rows
            if not r["documented"] and r["kind"] in REQUIRED_KINDS}


def report(everything: dict[Path, list[dict]], examples: bool, top: int | None, only: str | None) -> str:
    """Modules with the most gaps first; each gap on a line below its module."""
    scored = []
    for module, rows in everything.items():
        if only and module.as_posix() != only:
            continue
        lacking = [r for r in rows if not r["documented"]]
        no_example = [r for r in rows if r["documented"] and not r["example"]] if examples else []
        if lacking or no_example:
            scored.append((len(lacking) + len(no_example), module, lacking, no_example))
    scored.sort(key=lambda s: (-s[0], s[1].as_posix()))
    lines = []
    for count, module, lacking, no_example in scored[:top]:
        public = len(everything[module])
        lines.append(f"{count:5}  {module.as_posix()}  ({len(lacking)} undocumented"
                     + (f", {len(no_example)} without an example" if examples else "") + f" of {public})")
        if only:
            for r in lacking:
                lines.append(f"         {r['file']}:{r['line']}  {r['kind']} {r['symbol'] or '(module)'}  no docs")
            for r in no_example:
                lines.append(f"         {r['file']}:{r['line']}  {r['kind']} {r['symbol'] or '(module)'}  no example")
    total = sum(s[0] for s in scored)
    lines.append(f"{total} gaps in {len(scored)} modules")
    return "\n".join(lines)


def indented_code() -> list[str]:
    """`file:line` of each comment block that starts code by indenting it four spaces, outside a fence."""
    found = []
    for path in sorted(STDLIB.rglob("*.jai")):
        rel = path.relative_to(STDLIB)
        if {"tests", "bench", "examples", "fuzz", "target"} & set(rel.parts):
            continue
        fence, blank_before, inside = False, True, False
        for number, line in enumerate(path.read_text(errors="replace", encoding="utf-8").splitlines(), 1):
            text = line.lstrip()
            if not text.startswith("//"):
                fence, blank_before, inside = False, True, False
                continue
            body = text[2:].removeprefix(" ")
            if body.strip().startswith("```"):
                fence = not fence
                continue
            if fence:
                continue
            if not body.strip():
                blank_before = True
                continue
            indented = body.startswith("    ") or body.startswith("\t")
            if indented and blank_before and not inside:
                found.append(f"{path.relative_to(ROOT)}:{number}")
            inside = indented and (inside or blank_before)
            blank_before = False
    return found


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--update", action="store_true", help="rewrite tools/ci/undocumented_stdlib.txt from the tree")
    parser.add_argument("--report", action="store_true", help="print the gaps, worst module first")
    parser.add_argument("--examples", action="store_true", help="with --report: count documented items without an example too")
    parser.add_argument("--top", type=int, help="with --report: only the N worst modules")
    parser.add_argument("--module", help="with --report: list one module's gaps by line (e.g. Hash_Table)")
    args = parser.parse_args()
    everything = collect()
    if args.report:
        print(report(everything, args.examples, args.top, args.module))
        return 0
    missing = undocumented(everything)
    if args.update:
        ALLOWLIST.write_text("".join(f"{k}\n" for k in sorted(missing)), encoding="utf-8")
        print(f"{len(missing)} undocumented; wrote {ALLOWLIST.relative_to(ROOT)}")
        return 0
    allowed = {line for line in ALLOWLIST.read_text(encoding="utf-8").splitlines() if line}
    known = {key(m, r) for m, rows in everything.items() for r in rows}
    errors = []
    for k in sorted(missing - allowed):
        errors.append(f"undocumented public declaration: {k}\n  add a doc comment directly above it (docs/tools/doc-comments.md)")
    for k in sorted(allowed - missing):
        why = "is now documented" if k in known else "no longer exists"
        errors.append(f"{k} {why}; remove it from tools/ci/undocumented_stdlib.txt (python3 tools/ci/check_stdlib_docs.py --update)")
    for place in indented_code():
        errors.append(f"{place}: indented code in a comment; put it in a ```jai fence (or ```sh, or a plain ```)")
    for e in errors:
        print(e, file=sys.stderr)
    print(f"{len(missing)} undocumented, {len(allowed)} allowlisted", file=sys.stderr)
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
