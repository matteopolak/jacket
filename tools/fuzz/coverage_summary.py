#!/usr/bin/env python3
"""Summarize how much of the code one cargo-fuzz target's corpus reaches.

    python3 tools/fuzz/coverage_summary.py TARGET [--report DIR]

Run after `cargo fuzz coverage TARGET` (in fuzz/). It finds the coverage build of the target and
the profile cargo-fuzz merged (fuzz/coverage/TARGET/coverage.profdata), asks `llvm-cov export`
for per-file counts of this repository's crates, and appends to $GITHUB_STEP_SUMMARY (stdout
when that is unset) the target's line, function and region coverage, each crate's line
coverage, and the least-covered files. `--report DIR` also writes the full per-file table
(`llvm-cov report`) and the JSON summary there, for the workflow to upload.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit import rust
from toolkit.repo import ROOT

FUZZ = ROOT / "fuzz"
# Files of these lengths or more are listed among the least covered; smaller ones are noise.
MIN_LINES = 40
WORST = 12


def llvm_tool(name: str) -> Path:
    """`name` from the toolchain's llvm-tools component, which `cargo fuzz coverage` needs too."""
    sysroot = subprocess.run(["rustc", "--print", "sysroot"], env=rust.nightly_env(), capture_output=True, text=True, check=True, encoding="utf-8").stdout.strip()
    host = subprocess.run(["rustc", "-vV"], env=rust.nightly_env(), capture_output=True, text=True, check=True, encoding="utf-8").stdout
    triple = next(line.split(": ", 1)[1] for line in host.splitlines() if line.startswith("host: "))
    tool = Path(sysroot) / "lib" / "rustlib" / triple / "bin" / name
    if not tool.is_file():
        raise SystemExit(f"{tool} is missing: rustup component add llvm-tools-preview")
    return tool


def coverage_binary(target: str, target_dir: Path) -> Path:
    """The target's coverage build: `<target dir>/<triple>/coverage/<triple>/release/<target>`."""
    found = sorted(p for p in target_dir.glob(f"*/coverage/*/release/{target}") if p.is_file())
    if not found:
        raise SystemExit(f"no coverage build of {target} under {target_dir}: run `cargo fuzz coverage {target}` first")
    return found[0]


def crate_of(path: str) -> str | None:
    """`crates/<name>` for a file of this repository's crates (the fuzz harness counts as `fuzz`)."""
    try:
        parts = Path(path).resolve().relative_to(ROOT).parts
    except ValueError:
        return None
    if parts[:1] == ("crates",) and len(parts) > 2:
        return f"crates/{parts[1]}"
    if parts[:1] == ("fuzz",):
        return "fuzz"
    return None


def percent(covered: int, count: int) -> str:
    return f"{100 * covered / count:.1f}%" if count else "-"


def markdown(target: str, export: dict) -> str:
    """The summary section of one target from `llvm-cov export -summary-only` output."""
    files = []
    for data in export["data"]:
        for entry in data["files"]:
            crate = crate_of(entry["filename"])
            if crate is not None:
                files.append((crate, entry["filename"], entry["summary"]))

    total = {key: [0, 0] for key in ("lines", "functions", "regions")}
    crates: dict[str, list[int]] = {}
    for crate, _, summary in files:
        for key, pair in total.items():
            pair[0] += summary[key]["covered"]
            pair[1] += summary[key]["count"]
        crate_lines = crates.setdefault(crate, [0, 0])
        crate_lines[0] += summary["lines"]["covered"]
        crate_lines[1] += summary["lines"]["count"]

    out = [f"### Fuzz coverage: `{target}`", ""]
    out.append("| Lines | Functions | Regions |")
    out.append("| ---: | ---: | ---: |")
    out.append("| " + " | ".join(f"{percent(*total[key])} of {total[key][1]}" for key in ("lines", "functions", "regions")) + " |")
    out += ["", "| Crate | Lines covered | Lines |", "| --- | ---: | ---: |"]
    for crate, (covered, count) in sorted(crates.items(), key=lambda item: -item[1][1]):
        if covered:
            out.append(f"| `{crate}` | {percent(covered, count)} | {count} |")

    reached = {crate for crate, (covered, _) in crates.items() if covered}
    worst = sorted(
        (summary["lines"]["covered"] / summary["lines"]["count"], name, summary["lines"])
        for crate, name, summary in files
        if crate in reached and summary["lines"]["count"] >= MIN_LINES
    )[:WORST]
    if worst:
        out += ["", "Least-covered files of the crates it reaches:", "", "| File | Lines covered | Lines |", "| --- | ---: | ---: |"]
        for _, name, lines in worst:
            out.append(f"| `{Path(name).resolve().relative_to(ROOT)}` | {percent(lines['covered'], lines['count'])} | {lines['count']} |")
    return "\n".join(out) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("target")
    parser.add_argument("--report", type=Path, help="folder for the full report and JSON summary")
    parser.add_argument(
        "--target-dir", type=Path, default=FUZZ / "target", help="where `cargo fuzz coverage` built (default fuzz/target)"
    )
    args = parser.parse_args()

    profile = FUZZ / "coverage" / args.target / "coverage.profdata"
    if not profile.is_file():
        raise SystemExit(f"{profile} is missing: run `cargo fuzz coverage {args.target}` first")
    binary = coverage_binary(args.target, args.target_dir)
    llvm_cov = llvm_tool("llvm-cov")
    common = [str(binary), f"-instr-profile={profile}"]
    export = json.loads(subprocess.run([str(llvm_cov), "export", "-summary-only", *common], capture_output=True, text=True, check=True, encoding="utf-8").stdout)

    if args.report:
        args.report.mkdir(parents=True, exist_ok=True)
        (args.report / f"{args.target}.json").write_text(json.dumps(export), encoding="utf-8")
        report = subprocess.run([str(llvm_cov), "report", *common, "-ignore-filename-regex=(/rustc/|/\\.cargo/|/registry/)"],
                                capture_output=True, text=True, check=True, encoding="utf-8").stdout
        (args.report / f"{args.target}.txt").write_text(report, encoding="utf-8")

    text = markdown(args.target, export)
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as out:
            out.write(text + "\n")
    else:
        sys.stdout.write(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
