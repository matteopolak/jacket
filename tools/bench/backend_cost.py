#!/usr/bin/env python3
"""Instructions a native backend executes on real programs, whole builds and the backend alone.

Usage: python3 tools/bench/backend_cost.py [--jaic PATH] [--backends LIST] [--only NAMES]
       [--run NAMES] [--json FILE]

Each workload (examples from the repository and reviewed upstream projects that build a program) is copied into a
scratch folder and built in the gate's sandbox, single-threaded, once per backend. `LIST` names backends as jaic's
`-backend` does; a `-nodebug` suffix adds `-no_debug_info`, and `check` runs `-check` for the front end alone.
valgrind's callgrind counts the instructions: the whole build, and the backend's own part (its entry on the main
thread, `jaic::backend::native::generate::with`, and the jobs it runs on `jaic::pool`). The external linker is not
counted. Per IR instruction divides by the `jaic-codegen-input` count `-timings_raw` prints. A workload whose link
fails for a missing system library is still measured: everything before the link ran. The upstream projects come
from `python3 tools/bench/gate.py --fetch`. Each linked program's `.text` bytes are reported, and
for the workloads `--run` names (which may include `examples/raymarch`, measured only when named), the built
program also runs once in the sandbox under callgrind, which counts the program's own instructions. Explained in
docs/maintainers/tools/benchmarks.md.
"""

import argparse
import json
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from bench.sandbox import Sandbox
from bench.sandbox import environment as sandbox_environment
from bench.workloads import CORPUS, copy_tree
from toolkit.cli import add_jaic_argument
from toolkit.repo import ROOT, library_reads, stdlib_env

FLAGS = ["-serial_parse", "-threads", "1", "-no_color", "-timings_raw"]

# (name, folder copied, entry file inside it, from the upstream corpus)
WORKLOADS = [
    ("examples/game2d", "examples/game2d", "game/main.jai", False),
    ("examples/editor", "examples/editor", "main.jai", False),
    ("examples/sitegen", "examples/sitegen", "main.jai", False),
    ("examples/kvdb", "examples/kvdb", "main.jai", False),
    ("aoc2022-mimhufford", "mimhufford--AdventOfCode", "2022/2022.jai", True),
    ("aoc2022-15-rexim", "rexim--aoc-2022", "15/main.jai", True),
    ("aoc2023-02-rexim", "rexim--aoc-2023", "02/main.jai", True),
    ("jai-comparisons-multi", "contextfreecode--jai-comparisons", "multi.jai", True),
    ("validate_files", "onelivesleft--the-language", "src/validate_files.jai", True),
]

# Measured only when `--only` or `--run` names them: programs whose run is the point, not their build.
EXTRA = [
    ("examples/raymarch", "examples/raymarch", "main.jai", False),
]


def text_bytes(program: Path) -> int | None:
    """The size of a 64-bit little-endian ELF executable's `.text` section, or None for anything else."""
    data = program.read_bytes()
    if data[:6] != b"\x7fELF\x02\x01":
        return None
    shoff = int.from_bytes(data[0x28:0x30], "little")
    entsize, count, names = (int.from_bytes(data[at:at + 2], "little") for at in (0x3A, 0x3C, 0x3E))
    headers = [data[shoff + i * entsize:shoff + (i + 1) * entsize] for i in range(count)]
    strtab = int.from_bytes(headers[names][0x18:0x20], "little")
    for header in headers:
        name = strtab + int.from_bytes(header[0:4], "little")
        if data[name:data.index(b"\0", name)] == b".text":
            return int.from_bytes(header[0x20:0x28], "little")
    return None


def backend_only(profile: Path) -> int:
    """The backend's own instructions in a callgrind profile: its main-thread entry and its pool jobs."""
    text = subprocess.run(["callgrind_annotate", "--inclusive=yes", str(profile)], capture_output=True, text=True,
                          check=True, encoding="utf-8").stdout
    total = 0
    for line in text.splitlines():
        if "jaic::backend::native::generate::with " in line or ("HeapJob<" in line and "jaic::pool::units" in line):
            total += int(line.split()[0].replace(",", ""))
    return total


def measure(jaic: Path, scratch: Path, workload, backend: str, run_program: bool = False) -> dict:
    name, folder, entry, upstream = workload
    work = scratch / name.replace("/", "_") / backend
    source = (CORPUS if upstream else ROOT) / folder
    if not source.is_dir():
        raise SystemExit(f"{source} is missing: run `python3 tools/bench/gate.py --fetch`")
    copy_tree(source, work / "project")
    directory = work / "project" / Path(entry).parent
    base = backend.removesuffix("-nodebug")
    what = ["-check"] if backend == "check" else [
        "-exe", str(work / "out" / "program"), "-backend", base,
        *(["-no_debug_info"] if backend.endswith("-nodebug") else [])]
    (work / "out").mkdir(parents=True, exist_ok=True)
    profile = work / "callgrind.out"
    env = stdlib_env()
    sandbox = Sandbox(reads=[jaic.parent, *library_reads(env["JAIC_STDLIB"])], writes=[work])
    env = {**sandbox_environment(work / "sandbox"), "JAIC_STDLIB": env["JAIC_STDLIB"]}
    command = ["valgrind", "--tool=callgrind", f"--callgrind-out-file={profile}", str(jaic), Path(entry).name, *what,
               *FLAGS]
    run = subprocess.run(sandbox.wrap(command), cwd=directory, capture_output=True, text=True, env=env, timeout=7200, encoding="utf-8")
    result = {"built": run.returncode == 0}
    found = re.search(r"Collected : (\d+)", run.stderr)
    if found is None:
        raise SystemExit(f"callgrind counted nothing for {name} ({backend}):\n{run.stderr[-2000:]}")
    result["instructions"] = int(found.group(1))
    found = re.search(r"jaic-codegen-input: (\d+) (\d+)", run.stderr)
    if found:
        result["ir"] = int(found.group(2))
    if backend != "check":
        result["backend"] = backend_only(profile)
    if run.returncode:
        result["error"] = run.stderr[-400:]
    profile.unlink(missing_ok=True)
    program = work / "out" / "program"
    if result["built"] and program.is_file():
        result["text"] = text_bytes(program)
        if run_program:
            ran = subprocess.run(sandbox.wrap(["valgrind", "--tool=callgrind", f"--callgrind-out-file={profile}",
                                               str(program)]),
                                 cwd=directory, capture_output=True, text=True, env=env, timeout=7200, encoding="utf-8")
            found = re.search(r"Collected : (\d+)", ran.stderr)
            if ran.returncode or found is None:
                raise SystemExit(f"{name} ({backend}) did not run:\n{ran.stderr[-2000:]}")
            result["program"] = int(found.group(1))
            profile.unlink(missing_ok=True)
    return result


def report(results: dict) -> str:
    lines = ["workload, IR instructions, check build; per backend: whole build (per IR above check) "
             "[backend alone, per IR]"]
    for name, runs in results.items():
        check = runs.get("check", {}).get("instructions")
        ir = next((r["ir"] for r in runs.values() if r.get("ir")), None)
        cells = [name, str(ir), str(check)]
        for backend, r in runs.items():
            if backend == "check":
                continue
            whole = r["instructions"]
            above = (whole - check) // ir if check and ir else None
            alone = r["backend"] // ir if ir else None
            note = "" if r["built"] else " (link failed)"
            if r.get("text") is not None:
                note += f" text={r['text']:,}"
            if r.get("program") is not None:
                note += f" program={r['program']:,}"
            cells.append(f"{backend}={whole:,} ({above}) [{r['backend']:,}, {alone}]{note}")
        lines.append("  ".join(cells))
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    add_jaic_argument(parser, profile="release")
    parser.add_argument("--backends", default="check,direct,direct-nodebug,llvm,llvm-nodebug")
    parser.add_argument("--only", default="", help="workload names, comma-separated")
    parser.add_argument("--run", default="", help="workloads whose built programs also run under callgrind")
    parser.add_argument("--json", type=Path, help="also write the counts to this file")
    args = parser.parse_args()
    if shutil.which("valgrind") is None or shutil.which("callgrind_annotate") is None:
        raise SystemExit("valgrind (with callgrind_annotate) is needed")
    only = set(filter(None, args.only.split(",")))
    run = set(filter(None, args.run.split(",")))
    results = {}
    with tempfile.TemporaryDirectory(prefix="backend-cost-") as scratch:
        for workload in WORKLOADS + EXTRA:
            named = workload[0] in only or workload[0] in run
            if (only or workload in EXTRA) and not named:
                continue
            results[workload[0]] = {
                b: measure(args.jaic.resolve(), Path(scratch), workload, b,
                           workload[0] in run and not b.endswith("-nodebug") and b != "check")
                for b in args.backends.split(",")}
            print(f"{workload[0]}: done", file=sys.stderr, flush=True)
    if args.json:
        args.json.write_text(json.dumps(results, indent=1), encoding="utf-8")
    print(report(results))
    return 0


if __name__ == "__main__":
    sys.exit(main())
