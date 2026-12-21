#!/usr/bin/env python3
"""The suite built with `-backend direct`: what passes, what fails, and what direct declines.

Usage: python3 tools/ci/direct_default.py --jaic PATH --platform PLATFORM [--parts LIST]
       [--summary FILE] [--json FILE]

Every part passes `-backend direct` through its runner's own options; nothing changes jaic's default.
Parts (`--parts`, comma-separated, default every part the platform has):

- `stdlib`: the stdlib runtime tests built as native programs (tools/stdlib/stdlib_runtime.py
  --backend direct).
- `examples`, `corpus`, `regressions`: tools/differential/jaic_sweep.py --native --backend direct.
- `diff`: tools/differential/jaic_diff.py, `native` against `native-direct`, over the corpus and the
  regressions: the same programs give the same results.
- `bench`: the gate's workloads (tools/bench/backend_cost.py) built in the tools/bench sandbox with
  `-backend direct`. The upstream projects come from `tools/bench/gate.py --fetch`; a missing one
  is a failure, and a link that lacks a system library counts as compiled.
- `native`: the whole `jaic-cli` test suite with `JACKET_TEST_BACKEND=direct`, which starts every
  build with `-unoptimized_backend direct`: direct writes the unoptimized builds of tests that name
  no backend, and optimized builds stay with LLVM, as with direct as the default
  (crates/test-support/src/lib.rs). The report lists the tests that fail.
- `qemu`: on linux-x64 only, arm64 Linux programs built by direct and run under qemu
  (`cargo test -p jaic-direct --test a64_programs`).

A function direct declines fails its build with `direct does not support WHAT, in 'FUNCTION'`, and
`(N functions declined in all)` when more than one is. The report counts the declined functions over
every part and lists them by reason. A build direct refuses as a whole (a target it has no lowering
for) says `direct does not support WHAT` alone; the report counts the `jaic-cli` tests that failed
on one, by reason, and those alone do not fail the part. The exit status is 1 when a part fails; the CI job that runs
this does not block (crates/jaic-direct/src/lib.rs).
"""

import argparse
import collections
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.cli import utf8_output
from toolkit.repo import ROOT, stdlib_env

PARTS = ["stdlib", "examples", "corpus", "regressions", "diff", "bench", "native", "qemu"]

DECLINED = re.compile(r"direct does not support (.+?), in '([^']*)'(?: \((\d+) functions declined in all\))?")


def declines(text: str) -> list[tuple[str, str, int]]:
    """(what, first function, functions declined) for each refusal in `text`, each build once."""
    seen = {}
    for what, func, count in DECLINED.findall(text):
        seen[(what, func)] = max(seen.get((what, func), 0), int(count or 1))
    return [(what, func, n) for (what, func), n in seen.items()]


FAILED_TEST = re.compile(r"^\s*FAIL \[[^\]]*\] \([^)]*\) (\S+ \S+)", re.M)
SUMMARY = re.compile(r"Summary \[[^\]]*\] (\d+) tests? run: (\d+) passed")


REFUSAL = re.compile(r"direct does not support ([^\n]+)")
FAIL_HEADER = re.compile(r"^\s*FAIL \[[^\]]*\] \([^)]*\) \S+ \S+\s*$", re.M)


def refusals(text: str) -> collections.Counter:
    """How many failing tests of a nextest run `text` failed first on a build direct refuses as a
    whole (a flag or a target it does not support, not a declined function), by reason."""
    found = collections.Counter()
    for block in FAIL_HEADER.split(text)[1:]:
        for reason in REFUSAL.findall(block):
            if ", in '" not in reason:
                # A test that prints the error through `{:?}` ends it with `\n"` and more.
                found[re.split(r'\\n|"', reason)[0].strip()] += 1
                break
    return found


def failed_tests(text: str) -> list[str]:
    """The nextest summary of `text` and the tests it failed, each once, in order."""
    names = list(dict.fromkeys(FAILED_TEST.findall(text)))
    summary = SUMMARY.search(text)
    head = [f"{summary.group(2)} of {summary.group(1)} tests passed"] if summary else []
    return head + [f"failed: `{name}`" for name in names]


def only_refusals(text: str) -> bool:
    """Whether every test the nextest run `text` failed failed on a build direct refuses as a
    whole: what direct does not do yet, which the report tallies instead of failing the part."""
    failed = len(dict.fromkeys(FAILED_TEST.findall(text)))
    return failed > 0 and sum(refusals(text).values()) == failed


def run(command: list[str], env: dict, cwd: Path = ROOT, tail: int | None = 20000) -> tuple[bool, str]:
    """Runs `command`, echoing the last `tail` characters of its output (all of it for None);
    whether it passed and everything it printed."""
    utf8_output()  # the output holds the box drawing of nextest's reports, which a Windows console codec cannot encode
    print("$", " ".join(map(str, command)), flush=True)
    done = subprocess.run(command, cwd=cwd, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
                          errors="replace", encoding="utf-8")
    sys.stdout.write(done.stdout if tail is None else done.stdout[-tail:])
    return done.returncode == 0, done.stdout


def report_text(path: Path) -> str:
    return path.read_text(encoding="utf-8", errors="replace") if path.is_file() else ""


MISSING_LIBRARY = re.compile(
    r"cannot find -l\S+|unable to find library \S+|library not found for \S+"
    r"|library '[^']+' not found"
    r"|cannot open input file '[^']+\.lib'|could not open '[^']+\.lib'",
    re.IGNORECASE,
)


def missing_library(output: str):
    """The linker's complaint that a system library is not installed, or None.

    Covers the GNU, Apple and Microsoft linkers: `missing_library("LINK : fatal error LNK1181: cannot
    open input file 'sdl2.lib'")` matches the quoted import library.
    """
    return MISSING_LIBRARY.search(output)


def bench(jaic: Path, env: dict, scratch: Path) -> tuple[bool, str, list[str]]:
    """Builds each gate workload in the bench sandbox with `-backend direct`."""
    # The bench modules import each other as scripts do, from their own folder.
    sys.path.insert(0, str(ROOT / "tools" / "bench"))
    from bench.backend_cost import WORKLOADS
    from bench.sandbox import Sandbox
    from bench.sandbox import environment as sandbox_environment
    from bench.workloads import CORPUS, copy_tree

    ok, text, failed = True, [], []
    for name, folder, entry, upstream in WORKLOADS:
        source = (CORPUS if upstream else ROOT) / folder
        work = scratch / name.replace("/", "_")
        if not source.is_dir():
            ok = False
            failed.append(f"{name}: {source} is missing (tools/bench/gate.py --fetch)")
            continue
        copy_tree(source, work / "project")
        (work / "out").mkdir(parents=True, exist_ok=True)
        # The third-party libraries a program links, when the run points jaic at them.
        libraries = [Path(p) for p in env.get("JAIC_NATIVE_LIBS", "").split(os.pathsep) if p]
        sandbox = Sandbox(reads=[jaic.parent, Path(env["JAIC_STDLIB"]), *libraries], writes=[work])
        box_env = {**sandbox_environment(work / "sandbox"), "JAIC_STDLIB": env["JAIC_STDLIB"]}
        command = [str(jaic), Path(entry).name, "-backend", "direct", "-exe", str(work / "out" / "program"),
                   "-no_color"]
        done = subprocess.run(sandbox.wrap(command), cwd=work / "project" / Path(entry).parent, env=box_env,
                              capture_output=True, text=True, errors="replace", timeout=3600, encoding="utf-8")
        out = done.stdout + done.stderr
        text.append(out)
        # A link that fails for a system library the machine lacks still compiled everything.
        missing = missing_library(out)
        if done.returncode and missing:
            failed.append(f"{name}: compiled; the link lacks a system library ({missing.group(0)})")
        elif done.returncode:
            ok = False
            failed.append(f"{name}: {out.strip().splitlines()[-1] if out.strip() else done.returncode}")
        print(f"{name}: {'ok' if done.returncode == 0 else 'failed'}", flush=True)
    return ok, "\n".join(text), failed


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--jaic", type=Path, required=True)
    parser.add_argument("--platform", required=True, help="as tools/stdlib/stdlib_runtime.py names it")
    parser.add_argument("--parts", help="default: every part the platform has")
    parser.add_argument("--summary", type=Path, help="append a Markdown report here (a CI step summary)")
    parser.add_argument("--json", type=Path, help="write the results here")
    args = parser.parse_args()
    default = [p for p in PARTS if p != "qemu" or args.platform == "linux-x64"]
    parts = [p for p in args.parts.split(",") if p] if args.parts else default
    unknown = set(parts) - set(PARTS)
    if unknown:
        parser.error(f"unknown parts: {', '.join(sorted(unknown))}")
    jaic = args.jaic.resolve()
    env = {**os.environ, **stdlib_env()}
    results = {}
    found = []
    refused = collections.Counter()
    with tempfile.TemporaryDirectory(prefix="direct-default-") as scratch:
        scratch = Path(scratch)
        for part in parts:
            print(f"\n== {part}", flush=True)
            notes = []
            if part == "stdlib":
                report = scratch / "stdlib.json"
                ok, out = run([sys.executable, "-u", "tools/stdlib/stdlib_runtime.py", "--jaic", str(jaic),
                               "--platform", args.platform, "--modes", "native", "--backend", "direct",
                               "--report", str(report)], env)
                out += report_text(report)
            elif part in ("examples", "corpus", "regressions"):
                report = scratch / f"{part}.json"
                ok, out = run([sys.executable, "-u", "tools/differential/jaic_sweep.py", "--jaic", str(jaic),
                               "--native", "--backend", "direct", "--results", str(report), part], env)
                out += report_text(report)
            elif part == "diff":
                report = scratch / "diff.json"
                ok, out = run([sys.executable, "-u", "tools/differential/jaic_diff.py", "--jaic", str(jaic),
                               "--backends", "native,native-direct", "--json", str(report), "corpus",
                               "regressions"], env)
                out += report_text(report)
            elif part == "bench":
                ok, out, notes = bench(jaic, env, scratch)
            elif shutil.which("cargo") is None:
                ok, out = False, "cargo is needed for the native and qemu parts"
            elif part == "native":
                # Only the failing tests get a line, each with its whole output, all of it echoed:
                # the log says why each one failed on a host no one here can run.
                ok, out = run(["cargo", "nextest", "run", "--locked", "--no-fail-fast", "--status-level", "fail",
                               "--final-status-level", "fail", "--failure-output", "immediate", "-p",
                               "jaic-cli"], {**env, "JACKET_TEST_BACKEND": "direct"}, tail=None)
                notes = failed_tests(out)
                refused.update(refusals(out))

                # A refused build is tallied below, by reason; only another failure fails the part.
                if not ok and only_refusals(out):
                    ok = True
                    notes.insert(0, "every failure is a build direct refuses as a whole")
            else:
                ok, out = run(["cargo", "test", "--locked", "-p", "jaic-direct", "--test", "a64_programs", "--",
                               "--include-ignored"], env)
            part_declines = declines(out)
            found += [(part, *d) for d in part_declines]
            results[part] = {"passed": ok, "declined": sum(d[2] for d in part_declines), "notes": notes}
    total = sum(r["declined"] for r in results.values())
    by_reason = collections.Counter()
    for _, what, _, n in found:
        by_reason[what] += n
    lines = [f"### The suite with `-backend direct` ({args.platform})", "",
             "| Part | Result | Functions direct declined |", "| --- | --- | ---: |"]
    lines += [f"| {p} | {'passed' if r['passed'] else 'FAILED'} | {r['declined']} |" for p, r in results.items()]
    lines += ["", f"Functions direct declined, over every part: {total}."]
    if by_reason:
        lines += ["", "| Reason | Functions | First seen in |", "| --- | ---: | --- |"]
        first = {}
        for _, what, func, _ in found:
            first.setdefault(what, func)
        lines += [f"| {what} | {n} | `{first[what]}` |" for what, n in by_reason.most_common()]
    if refused:
        lines += ["", f"`jaic-cli` tests whose build direct refused as a whole: {sum(refused.values())}.", "",
                  "| Direct does not support | Tests |", "| --- | ---: |"]
        lines += [f"| {reason} | {n} |" for reason, n in refused.most_common()]
    for part, r in results.items():
        lines += [f"- {part}: {note}" for note in r["notes"]]
    text = "\n".join(lines) + "\n"
    print("\n" + text)
    if args.summary:
        with args.summary.open("a", encoding="utf-8") as f:
            f.write(text)
    if args.json:
        args.json.write_text(json.dumps({"parts": results, "declined": total,
                                         "declines": [list(d) for d in found], "refused": dict(refused)},
                                        indent=1), encoding="utf-8")
    return 0 if all(r["passed"] for r in results.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
