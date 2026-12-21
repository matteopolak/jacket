#!/usr/bin/env python3
"""Fail when the compiler allocates or executes noticeably more than the committed baseline says it should.

Usage: tools/bench/gate.py [--jaic PATH] [--baseline FILE] [--update] [--threshold PCT] [--no-instructions]

Wall-clock time is too noisy on shared runners to gate on (docs/maintainers/tools/benchmarks.md). These counts are not:
for a fixed workload, flags and binary, the allocation counts `jaic -timings_raw` reports (`jaic-alloc:` lines) and
the instructions valgrind's cachegrind executes are the same on every run. Each workload (hello world, generated
programs up to 60,000 lines, example programs from the repository and reviewed upstream projects; `-check`
and native builds) is run
single-threaded; the metrics are compared with
`tools/bench/gate-baseline.json`, kept per platform (`linux-x86_64`), and a metric that grew by more than its
threshold fails. A platform without a baseline, or without valgrind for the instruction counts, skips what it
cannot measure. Explained in docs/maintainers/tools/perf-gate.md, including how to update the baseline.
"""

import argparse
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
import benchgen
from bench.sandbox import Sandbox
from bench.workloads import native_libs_dir
from bench.sandbox import environment as sandbox_environment
from bench.workloads import CORPUS, copy_tree
from toolkit.cli import add_jaic_argument
from toolkit.repo import ROOT, stdlib_env

BASELINE = ROOT / "tools/bench/gate-baseline.json"
# Single-threaded and without the parse-ahead crawl: the same work in the same order every run.
FLAGS = ["-serial_parse", "-threads", "1", "-timings_raw", "-no_color"]
# Allowed growth, in percent, per metric. Allocation counts do not move with the machine, only with the code;
# instructions also follow the libc and valgrind versions of the runner image.
THRESHOLDS = {"alloc_blocks": 2.0, "alloc_bytes": 3.0, "instructions": 4.0}
# Shrinking by more than this asks for the baseline to be updated, so the gate keeps its bite.
IMPROVED = 5.0

HELLO = '#import "Basic";\nmain :: () { print("hello\\n"); }\n'
# A build metaprogram that reads every TYPECHECKED message: counts what it holds and walks the nodes, so the
# export of the code trees shows up in the counts (a metaprogram that never names the message skips it).
READER = '''#import "Basic";
#import "Compiler";

build :: () {
    set_build_options_dc(.{ do_output = false });
    w := compiler_create_workspace("gate");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_file("%/main.jai", w);

    declarations, nodes: s64;
    while true {
        message := compiler_wait_for_message();
        if message.kind == .TYPECHECKED {
            typechecked := cast(*Message_Typechecked) message;
            declarations += typechecked.declarations.count;
            for typechecked.all nodes += it.subexpressions.count;
        }
        if message.kind == .COMPLETE break;
    }
    compiler_end_intercept(w);
    print("typechecked: % declarations, % nodes\\n", declarations, nodes);
}

#run build();
'''
# Example programs checked as they are, from the repository (their own folders, not copies).
REAL_PROGRAMS = ("game2d/game", "editor", "sitegen", "kvdb")
REAL_PROGRAM_NAMES = tuple(f"{name}/check" for name in REAL_PROGRAMS)
# Reviewed upstream projects (docs/maintainers/tools/perf-gate.md#upstream-projects): one entry file each, checked in a
# sandboxed copy of its project. Each entry is {"path": "<owner>--<repo>/<entry>.jai", "args": [jaic arguments]}.
CORPUS_LIST = ROOT / "tools/bench/gate-corpus.json"
ALLOC = re.compile(r"^jaic-alloc: total (\d+) (\d+)$", re.M)
IREFS = re.compile(r"I\s+refs:\s+([\d,]+)")


def platform_key() -> str:
    return f"{platform.system().lower()}-{platform.machine().lower()}"


def corpus_entries():
    return json.loads(CORPUS_LIST.read_text(encoding='utf-8'))


def expected_failures() -> dict[str, dict]:
    """Workload name -> its `expected_failure` ({"reason", "output_contains"}) for the entries that have one."""
    return {f"{e['path'].split('/')[0]}/check": e["expected_failure"] for e in corpus_entries() if "expected_failure" in e}


def judge(name: str, expected: dict | None, failure: str | None):
    """Settle one workload into (outcome, text): "ok" (measure it), "xfail" (skip it) or "fail".

    A workload with an expected failure is skipped while it fails with the recorded output, still fails when
    it fails differently, and fails once it succeeds, so the entry gets removed.
    """
    if expected is None:
        return ("ok", "") if failure is None else ("fail", f"{name}: {failure}")
    if failure is None:
        return "fail", f"{name}: passes now; remove its expected_failure from {CORPUS_LIST.name}"
    if expected["output_contains"] in failure:
        return "xfail", f"{name}: expected failure, not measured: {expected['reason']}"
    return "fail", (f"{name}: failed differently than expected ({expected['output_contains']!r} not in the output):\n"
                    f"{failure}")


def corpus_repositories(entries) -> list[str]:
    """The `owner/repo` names `tools/fetch_upstreams.py --only` takes for `entries`."""
    return sorted({entry["path"].split("/")[0].replace("--", "/", 1) for entry in entries})


def corpus_workloads(scratch: Path, entries):
    """`entries`, each in a copy of its project under `scratch` with links resolved, since a check may write
    next to its sources and the sandbox allows writes only there. Named after the project folder."""
    missing = sorted({e["path"].split("/")[0] for e in entries if not (CORPUS / e["path"].split("/")[0]).is_dir()})
    if missing:
        raise SystemExit(f"{len(missing)} upstream projects missing from {CORPUS} ({', '.join(missing[:5])}); run "
                         "python3 tools/bench/gate.py --fetch")
    if reason := Sandbox.available():
        raise SystemExit(f"the upstream projects run only in the sandbox, which is unavailable: {reason}")
    out = []
    for entry in entries:
        project, _, inside = entry["path"].partition("/")
        copy = scratch / "corpus" / project / "tree"
        if not copy.exists():
            copy_tree(CORPUS / project, copy)
        entry_file = copy / inside
        out.append((f"{project}/check", entry_file.parent, entry_file.name, ["-check", *entry.get("args", [])], True))
    return out


def workloads(scratch: Path):
    """(name, directory of the program, entry file, extra jaic arguments, whether it runs sandboxed).

    Each generated or copied program sits alone in a folder of its own: jaic's unused-parameter rule reads the
    `.jai` files beside the entry file's folder and in its parent's folders, so neighbours would add their size to
    its counts."""
    hello = scratch / "hello" / "program"
    hello.mkdir(parents=True)
    (hello / "main.jai").write_text(HELLO, encoding='utf-8')
    gens = {}
    # Corpus-shaped programs (tools/bench/corpus-shape.json): (lines, files).
    for lines, files in ((2000, 1), (10000, 1), (60000, 1), (60000, 8)):
        directory = scratch / f"gen-{lines // 1000}k-{files}f" / "program"
        directory.mkdir(parents=True)
        for name, text in benchgen.generate(lines, 1, files).items():
            (directory / name).write_text(text, encoding='utf-8')
        gens[lines, files] = directory
    meta = scratch / "gen-2k-meta" / "run"
    (meta / "program").mkdir(parents=True)
    for name, text in benchgen.generate(2000, 1, 1).items():
        (meta / "program" / name).write_text(text, encoding='utf-8')
    (meta / "main.jai").write_text(READER.replace("%/main.jai", str(meta / "program") + "/main.jai"), encoding='utf-8')
    own = [
        ("hello/check", hello, ["-check"]),
        ("hello/build", hello, ["-exe", str(scratch / "hello-out")]),
        ("gen-2k/check", gens[2000, 1], ["-check"]),
        ("gen-2k/build", gens[2000, 1], ["-exe", str(scratch / "gen2-out")]),
        ("gen-10k/check", gens[10000, 1], ["-check"]),
        ("gen-10k/build", gens[10000, 1], ["-exe", str(scratch / "gen10-out")]),
        # Our own code generator (docs/maintainers/native/direct-backend.md), on the same programs.
        ("hello/build-direct", hello, ["-exe", str(scratch / "hello-direct-out"), "-backend", "direct"]),
        ("gen-2k/build-direct", gens[2000, 1], ["-exe", str(scratch / "gen2-direct-out"), "-backend", "direct"]),
        ("gen-10k/build-direct", gens[10000, 1], ["-exe", str(scratch / "gen10-direct-out"), "-backend", "direct"]),
        ("gen-60k/check", gens[60000, 1], ["-check"]),
        ("gen-60k-8files/check", gens[60000, 8], ["-check"]),
        ("gen-2k/meta", meta, []),
        # Real programs: the shapes a generator misses (modules, polymorphs, compile-time code).
        *((name, ROOT / "examples" / program, ["-check"]) for name, program in zip(REAL_PROGRAM_NAMES, REAL_PROGRAMS)),
    ]
    return [(name, directory, "main.jai", extra, False) for name, directory, extra in own] + corpus_workloads(scratch, corpus_entries())


def parse_allocations(stderr: str):
    match = ALLOC.search(stderr)
    return (int(match.group(1)), int(match.group(2))) if match else None


def parse_instructions(stderr: str):
    match = IREFS.search(stderr)
    return int(match.group(1).replace(",", "")) if match else None


class Failed(Exception):
    """A workload's compile failed; the message holds its command and the end of its output."""


def measure(jaic: Path, scratch: Path, workload, instructions: bool):
    _, directory, entry, args, sandboxed = workload
    command = [str(jaic), entry, *args, *FLAGS]
    env = stdlib_env()
    wrap = list
    if sandboxed:
        # No network; reads limited to the system, the compiler and the stdlib; writes to the scratch folder.
        reads = [jaic.parent, Path(env["JAIC_STDLIB"])]
        env = {**sandbox_environment(scratch / "sandbox"), "JAIC_STDLIB": env["JAIC_STDLIB"]}
        # The native libraries a project's compile-time code loads (Focus decodes images at compile time).
        libs = native_libs_dir()
        if libs.is_dir():
            reads.append(libs)
            env["JAIC_NATIVE_LIBS"] = str(libs)
        sandbox = Sandbox(reads=reads, writes=[scratch])
        wrap = sandbox.wrap
    run = subprocess.run(wrap(command), cwd=directory, capture_output=True, text=True, env=env, timeout=600, encoding="utf-8")
    if run.returncode:
        raise Failed(f"{' '.join(command)} in {directory} failed ({run.returncode}):\n{run.stderr[-2000:]}")
    counts = parse_allocations(run.stderr)
    if counts is None:
        raise SystemExit("jaic printed no `jaic-alloc: total` line; is -timings_raw built in?")
    result = {"alloc_blocks": counts[0], "alloc_bytes": counts[1]}
    if instructions:
        valgrind = subprocess.run(
            wrap(["valgrind", "--tool=cachegrind", "--cache-sim=no", "--cachegrind-out-file=/dev/null", *command]),
            cwd=directory, capture_output=True, text=True, env=env, timeout=3600, encoding="utf-8",
        )
        found = parse_instructions(valgrind.stderr)
        if valgrind.returncode or found is None:
            raise Failed(f"valgrind failed ({valgrind.returncode}):\n{valgrind.stderr[-2000:]}")
        result["instructions"] = found
    return result


def compare(baseline: dict, current: dict, threshold_scale: float = 1.0):
    """(regressions, improvements, rows): each a list of text; rows are (workload, metric, base, now, change %)."""
    regressions, improvements, rows = [], [], []
    for name, metrics in sorted(current.items()):
        for metric, now in sorted(metrics.items()):
            base = baseline.get(name, {}).get(metric)
            if base is None:
                regressions.append(f"{name} {metric}: no baseline entry; run with --update")
                continue
            change = 100 * (now - base) / base if base else 0.0
            rows.append((name, metric, base, now, change))
            limit = THRESHOLDS[metric] * threshold_scale
            if change > limit:
                regressions.append(f"{name} {metric}: {base:,} -> {now:,} ({change:+.1f}%, limit +{limit:.1f}%)")
            elif change < -IMPROVED:
                improvements.append(f"{name} {metric}: {base:,} -> {now:,} ({change:+.1f}%)")
    for name in sorted(set(baseline) - set(current)):
        regressions.append(f"{name}: in the baseline but not measured; run with --update")
    return regressions, improvements, rows


def table(rows) -> str:
    out = ["| workload | metric | baseline | now | change |", "|---|---|---:|---:|---:|"]
    out += [f"| {n} | {m} | {b:,} | {c:,} | {d:+.1f}% |" for n, m, b, c, d in rows]
    return "\n".join(out)


def wants_instructions(skip: bool) -> bool:
    """Whether to count instructions; exits with an install hint when valgrind is missing and `skip` is false."""
    if skip:
        return False
    if shutil.which("valgrind") is None:
        sys.exit("gate: valgrind is not installed (apt install valgrind); pass --no-instructions to compare allocations only")
    return True


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    add_jaic_argument(parser, profile="release")
    parser.add_argument("--baseline", type=Path, default=BASELINE)
    parser.add_argument("--update", action="store_true", help="write this platform's measurements into the baseline")
    parser.add_argument("--threshold", type=float, default=1.0, help="multiply every threshold by this")
    parser.add_argument("--no-instructions", action="store_true", help="skip the valgrind runs")
    parser.add_argument("--fetch", action="store_true", help="fetch the upstream projects the gate checks, then exit")
    args = parser.parse_args()
    if args.fetch:
        fetch = [sys.executable, str(ROOT / "tools/fetch_upstreams.py"), "--only", *corpus_repositories(corpus_entries())]
        return subprocess.run(fetch).returncode
    instructions = wants_instructions(args.no_instructions)
    if not instructions:
        print("instruction counts skipped (--no-instructions)", file=sys.stderr)
    key = platform_key()
    with tempfile.TemporaryDirectory(prefix="perf-gate-") as scratch:
        scratch = Path(scratch).resolve()
        jaic = args.jaic.resolve()
        current, failures = {}, []
        expected = expected_failures()
        for workload in workloads(scratch):
            name = workload[0]
            result, failure = None, None
            try:
                result = measure(jaic, scratch, workload, instructions)
            except Failed as error:
                failure = str(error)
            outcome, text = judge(name, expected.get(name), failure)
            if outcome == "ok":
                current[name] = result
            elif outcome == "xfail":
                print(text, file=sys.stderr)
            else:
                failures.append(text)
        if failures:
            raise SystemExit(f"{len(failures)} workloads failed:\n\n" + "\n\n".join(failures))
    data = json.loads(args.baseline.read_text(encoding='utf-8')) if args.baseline.exists() else {"format": 1, "platforms": {}}
    if args.update:
        data["platforms"][key] = current
        args.baseline.write_text(json.dumps(data, indent=2, sort_keys=True) + "\n", encoding='utf-8')
        print(f"wrote {key} to {args.baseline}")
        print(json.dumps({key: current}, indent=2, sort_keys=True))
        return 0
    baseline = data["platforms"].get(key)
    if baseline is None:
        print(f"no baseline for {key} in {args.baseline}; measured only:\n{json.dumps(current, indent=2, sort_keys=True)}")
        return 0
    if not instructions:
        baseline = {name: {m: v for m, v in metrics.items() if m != "instructions"} for name, metrics in baseline.items()}
    regressions, improvements, rows = compare(baseline, current, args.threshold)
    report = table(rows)
    print(report)
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as summary:
            summary.write(f"## Performance gate ({key})\n\n{report}\n")
    for line in improvements:
        print(f"improved, consider updating the baseline: {line}", file=sys.stderr)
    for line in regressions:
        print(f"REGRESSION {line}", file=sys.stderr)
    if regressions:
        print("If the growth is intended, update the baseline (docs/maintainers/tools/perf-gate.md).", file=sys.stderr)
    return 1 if regressions else 0


if __name__ == "__main__":
    sys.exit(main())
