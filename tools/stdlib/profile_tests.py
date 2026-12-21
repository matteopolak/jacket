#!/usr/bin/env python3
"""Ranks the cases of a `jacket test` run by wall time and shows where each slow case spends it.

    python3 tools/stdlib/profile_tests.py [--jacket PATH] [--top N] [--split N]
        [--json FILE] [--from FILE] [-- JACKET_TEST_ARGS...]

Runs `jacket test --format json` (every stdlib module unless the arguments after `--` narrow it, for
example `--interp`, `--path stdlib/Extensions/Json` or `-- -O2`) and prints:

- the run's wall time against the sum of the cases' times (how well the run was parallel),
- time by kind (unit test, golden, compile-fail, doc) and by module,
- the N slowest cases.

`--split N` takes the N slowest golden and compile-fail cases, builds each alone with
`jaic -timings_raw` and runs the program, so a case's time reads as front end, codegen, link, run, plus the
function the backend spent longest on. Unit tests and doc examples have no split: a module's unit tests
are one program built once per root, and a doc example is built from generated source.

Case times from the full run include waiting for CPU (a run uses every core), so they overstate; the
split runs one case at a time and is the number to trust.

`--json FILE` keeps the case table; `--from FILE` reads a table (or `jacket test --format json` output)
instead of running anything, so a report can be reprinted or split later.

Use a release `jaic` and `jacket` (`cargo build --release -p jaic-cli -p jacket`) and keep other builds
off the machine while it runs.
"""

import argparse
import json
import os
import subprocess
import sys
import tempfile
import time
from collections import defaultdict
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.cli import default_jaic
from toolkit.host import exe_name
from toolkit.repo import ROOT


def read_events(lines):
    """The cases among the JSON lines of `jacket test --format json`, as dicts with `name`,
    `kind`, `file`, `status`, `seconds`, plus the run's `wall` seconds (None when it never finished).

    For example a `{"type":"test","event":"passed","name":"A::b","kind":"test","duration":0.5}` line
    is `{"name": "A::b", "kind": "test", "file": None, "status": "passed", "seconds": 0.5}`."""
    cases, wall = [], None
    for line in lines:
        line = line.strip()
        if not line.startswith("{"):
            continue
        try:
            event = json.loads(line)
        except json.JSONDecodeError:
            continue
        if event.get("type") == "run" and event.get("event") == "finished":
            wall = float(event.get("duration", 0))
        elif event.get("type") == "test" and "duration" in event:
            cases.append(
                {
                    "name": event["name"],
                    "kind": event.get("kind", "test"),
                    "file": event.get("file"),
                    "status": event["event"],
                    "seconds": float(event["duration"]),
                }
            )
    return cases, wall


def module_of(name):
    """The module a case name starts with: `Json` for `Json::variant`, `doc: Extensions/Gltf...` ->
    `Extensions/Gltf`."""
    if name.startswith("doc: "):
        return name[5:].split(".")[0]
    return name.split("::")[0]


def summarize(cases):
    """({kind: (count, seconds)}, {module: (count, seconds)}) over `cases`."""
    kinds, modules = defaultdict(lambda: [0, 0.0]), defaultdict(lambda: [0, 0.0])
    for case in cases:
        for table, key in ((kinds, case["kind"]), (modules, module_of(case["name"]))):
            table[key][0] += 1
            table[key][1] += case["seconds"]
    return kinds, modules


def split_case(jaic, case, env):
    """Seconds of one case's source as {"front end", "codegen", "link", "total", "build" (wall of the
    compile process), "run"}; None when it has no source file or does not build alone."""
    source = case.get("file")
    if not source or not Path(source).is_file() or case["kind"] in ("test", "doc"):
        return None
    source = Path(source)
    if case["kind"] == "compile_fail":
        command = [str(jaic), source.name, "-check", "-quiet", "-no_color", "-timings_raw"]
        exe = None
    else:
        exe = Path(tempfile.mkdtemp(prefix="profile-tests-")) / exe_name("case")
        command = [str(jaic), source.name, "-quiet", "-timings_raw", "-exe", str(exe)]
    started = time.monotonic()
    built = subprocess.run(command, cwd=source.parent, env=env, capture_output=True, text=True, encoding="utf-8")
    result = {"build": time.monotonic() - started, "run": 0.0}
    for text in (built.stdout, built.stderr):
        for line in text.splitlines():
            words = line.split()
            if line.startswith("jaic-timing: ") and not line.startswith("jaic-timing: interp"):
                result[" ".join(words[1:-2])] = float(words[-2])
            elif line.startswith("jaic-slow-function: ") and "slowest" not in result:
                result["slowest"] = (float(words[1]), int(words[2]), words[3])
    if exe and exe.is_file():
        started = time.monotonic()
        subprocess.run([str(exe)], cwd=source.parent, env=env, capture_output=True, timeout=300)
        result["run"] = time.monotonic() - started
        exe.unlink()
    return result


def render(cases, wall, top, splits=None):
    """The report text."""
    lines = []
    total = sum(case["seconds"] for case in cases)
    lines.append(f"{len(cases)} cases, {total:.1f}s of case time" + (f" in {wall:.1f}s wall ({total / wall:.1f}x)" if wall else ""))
    kinds, modules = summarize(cases)
    lines.append("")
    lines.append("by kind:")
    for kind, (count, seconds) in sorted(kinds.items(), key=lambda item: -item[1][1]):
        lines.append(f"  {kind:<14}{count:>6} cases {seconds:>9.1f}s {seconds / count:>7.2f}s each")
    lines.append("")
    lines.append(f"slowest {top} modules:")
    for module, (count, seconds) in sorted(modules.items(), key=lambda item: -item[1][1])[:top]:
        lines.append(f"  {seconds:>8.1f}s {count:>5} cases  {module}")
    lines.append("")
    lines.append(f"slowest {top} cases:")
    for case in sorted(cases, key=lambda c: -c["seconds"])[:top]:
        lines.append(f"  {case['seconds']:>8.2f}s  {case['kind']:<12} {case['name']}")
    if splits:
        lines.append("")
        lines.append("split of the slowest sourced cases (jaic -timings_raw, then the program):")
        lines.append(f"  {'case':<48} {'front':>6} {'codegen':>8} {'link':>6} {'build':>6} {'run':>6}  slowest function")
        for name, part in splits:
            slowest = part.get("slowest")
            note = f"{slowest[2]} ({slowest[0]:.2f}s, {slowest[1]} instructions)" if slowest else ""
            lines.append(
                f"  {name[:48]:<48} {part.get('front end', 0):>6.2f} {part.get('codegen', 0):>8.2f} "
                f"{part.get('link', 0):>6.2f} {part['build']:>6.2f} {part['run']:>6.2f}  {note}"
            )
    return "\n".join(lines)


def run_jacket(jacket, extra):
    """The JSON lines of `jacket test --format json -q EXTRA...` run from the repository root."""
    process = subprocess.Popen(
        [str(jacket), "test", "-q", "--format", "json", *extra],
        cwd=ROOT,
        stdout=subprocess.PIPE,
        text=True, encoding="utf-8",
    )
    lines = list(process.stdout)
    process.wait()
    return lines


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--jacket", help="jacket binary (default: beside the release jaic)")
    parser.add_argument("--jaic", help="jaic binary for --split (default: the one beside jacket)")
    parser.add_argument("--top", type=int, default=30)
    parser.add_argument("--split", type=int, default=0, help="split the N slowest sourced cases into compile phases and run")
    parser.add_argument("--json", help="write the case table here")
    parser.add_argument("--from", dest="source", help="read a case table or jacket JSON lines instead of running")
    parser.add_argument("rest", nargs="*", help="after `--`: arguments for `jacket test`")
    args = parser.parse_args(argv)

    wall = None
    if args.source:
        text = Path(args.source).read_text(encoding="utf-8")
        if text.lstrip().startswith("{") and '"cases"' in text.split("\n", 1)[0]:
            table = json.loads(text)
            cases, wall = table["cases"], table.get("wall")
        else:
            cases, wall = read_events(text.splitlines())
    else:
        jacket = Path(args.jacket) if args.jacket else Path(default_jaic()).with_name(exe_name("jacket"))
        cases, wall = read_events(run_jacket(jacket, args.rest))
    if args.json:
        Path(args.json).write_text(json.dumps({"wall": wall, "cases": cases}), encoding="utf-8")

    splits = []
    if args.split:
        jaic = Path(args.jaic) if args.jaic else Path(args.jacket or default_jaic()).with_name(exe_name("jaic"))
        env = dict(os.environ, JAIC_STDLIB=os.environ.get("JAIC_STDLIB", str(ROOT / "stdlib")))
        for case in sorted(cases, key=lambda c: -c["seconds"]):
            if len(splits) == args.split:
                break
            part = split_case(jaic, case, env)
            if part:
                splits.append((case["name"], part))
    print(render(cases, wall, args.top, splits))


if __name__ == "__main__":
    main(sys.argv[1:])
