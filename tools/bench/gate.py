#!/usr/bin/env python3
"""Fail when the compiler allocates or executes noticeably more than the committed baseline says it should.

Usage: tools/bench/gate.py [--jaic PATH] [--baseline FILE] [--update] [--threshold SCALE] [--no-instructions] [--fetch]

Wall-clock time is too noisy on shared runners to gate on. These counts are not: for a fixed workload, flags and
binary, the allocation counts `jaic -timings_raw` reports (`jaic-alloc:` lines) and the instructions valgrind's
cachegrind executes are the same on every run. Each workload is run single-threaded; the metrics are compared with
`tools/bench/gate-baseline.json`, kept per platform (`linux-x86_64`), and a metric that grew by more than its
threshold fails.

`.github/workflows/perf-gate.yml` runs the gate (job `performance gate`) and `scaling.py` (job `scaling`) on pull
requests and pushes to main that touch the compiler, the stdlib, the examples or these files. `compile-bench.yml`
measures wall-clock time but cannot block. `scaling.py` fails a change that makes a compile or an editor session
cost more than linearly more as its input grows.

## Gated compiles

Fixed single-threaded compiles (`-serial_parse -threads 1`):

- hello world, `-check`, a native build and a build with `-backend direct`;
- corpus-shaped `tools/bench/benchgen.py` programs (`tools/bench/corpus-shape.json`): 2,000 and 10,000 lines (`-check`, a native build and a `-backend direct` build each), and 60,000 lines in one file and in eight (`-check`);
- `gen-2k/meta`, a metaprogram that reads every `Message_Typechecked` (guards the export of code trees to metaprograms);
- `unused-*`, an empty `main` with one import (`Basic`, `File`, `Extensions/Hash_Map`, `Extensions/Http`, `Extensions/UI`) or none (`unused-none`), `-check`: what a program pays for a module it imports and does not use;
- the examples `game2d/game`, `editor`, `sitegen` and `kvdb` with `-check`, for what generated code lacks: modules, polymorphs and compile-time code. A change to these examples moves their numbers, so it updates the baseline too;
- the reviewed upstream projects listed in `tools/bench/gate-corpus.json`, `-check`, one entry file each, from Jails and generated-code libraries down to small examples. `focus-editor--focus/first.jai` is a build program that reads every `Message_Typechecked`, which no other workload does, so a slowdown of the export of typed code shows there.

All workloads run; a failure lists every workload that failed, with the end of its output.

## Upstream projects

`tools/bench/gate-corpus.json` lists them, one entry per project:

```json
{"path": "rluba--jaison/tests.jai"},
{"path": "SogoCZE--Jails/server/main.jai", "args": ["-import_dir", "../modules"]}
```
An entry whose check fails on purpose, because jaic applies a strict rule, carries `"expected_failure": {"reason": "...", "output_contains": "..."}`. While the compile fails with output containing `output_contains`, the gate reports it and skips it: no measurement, no baseline entry. A different failure still fails the gate. A compile that succeeds fails the gate until the entry is removed.

`gate.py --fetch` fetches them (`tools/fetch_upstreams.py --only`). The native libraries built by `tools/native_libs/build_native_libs.py` are readable in the sandbox and found through `JAIC_NATIVE_LIBS` (the default is the build script's output folder), since Focus decodes an image at compile time (`stb_image`; the workflow builds it). Each project is copied into the scratch folder and compiled in the `tools/bench` sandbox: no network, writes only to the scratch folder. A missing project or sandbox fails with the command that fixes it.

To add one:

1. Pick an entry from `corpus/upstreams.json` that is not `disabled`, not `"review": "pending"` and needs no `setup`, `copy` or `link`.
2. Run `tools/corpus/scan_upstream.py <owner>--<repo>` and read every build-context finding, plus the `#run` code and build program the entry reaches.
3. Leave out entries whose compile-time code runs host tools to do its work (a C compiler, an assembler, cmake): their counts would follow the machine. A version stamp from `git rev-parse` fails the same way everywhere and is fine.
4. Check that it passes `-check` on Linux, then update the baseline.

Per compile:

| Metric | Source | Threshold |
| --- | --- | --- |
| `alloc_blocks` | `jaic-alloc: total` line of `jaic -timings_raw` | +2% |
| `alloc_bytes` | same line | +3% |
| `instructions` | `valgrind --tool=cachegrind` "I refs" of the `jaic` process | +4% |

A metric more than 5% below baseline prints a note to update it, so improvements are locked in. The baseline has one entry per platform (`linux-x86_64`). A platform without an entry measures but passes. Without valgrind the gate stops with an install hint, and `--no-instructions` compares only allocations. `--threshold` multiplies every threshold (`--threshold 2` doubles them).

## Updating the baseline

When growth is intended, regenerate it on the CI runner type:

1. Run the "performance gate" workflow on your branch with `update` ticked.
2. Download the `gate-baseline` artifact and replace `tools/bench/gate-baseline.json`.
3. Commit it with the change that moved the numbers, and say why.

Locally, `python3 tools/bench/gate.py --update --baseline /tmp/mine.json` records your own platform without touching the committed file.

## Scaling

A fixed workload hides a quadratic term: at a few thousand lines it is noise, in a large project it is a minute. `tools/bench/scaling.py` runs each shape of `tools/bench/scalegen.py` at four sizes (N, 2N, 4N, 8N; three for the shapes that set `steps=2`) and a small floor size, counts the instructions each run executes, and fails when the cost grows faster than the size.

```text
python3 tools/bench/scaling.py --jaic target/release/jaic
```
- `--list` shows the shapes, sizes and limits; `--shape NAME` (repeatable) runs some; `-v` prints every size's cost.
- The language-server shapes run the `lsp_scaling` example (`cargo build --release -p jai-language-server --example lsp_scaling`; found in the target directory or given with `--session`). `--no-lsp` skips them.
- Instructions come from valgrind's cachegrind. `--counter perf` uses `perf stat` instead, far faster, where `perf_event_paranoid` allows it.
- `--jaic` and `--stdlib` belong together: measure an older compiler with its own standard library.

The cost of the floor size (the standard library and start-up) is subtracted before the fit. The exponent is the least-squares slope of log(cost - floor cost) against log(size - floor size). `last step` is the exponent between the two largest sizes alone, which a term that only matters late shows first. A shape fails above its `limit`: 1.3 (`scalegen.DEFAULT_LIMIT`) unless the shape sets a higher one and gives its reason in `bound`. A shape whose largest size adds under 25% to the floor measures nothing and fails too; raise its sizes.

The compile shapes:

| Shape | What grows |
| --- | --- |
| `waiting_lookups`, `waiting_poly`, `waiting_many` | conditionals waiting for names a build program adds, and the lookups that re-check them |
| `type_table_waiting` | compile-time type table rebuilds that lay out structs waiting on a name |
| `struct_layouts` | struct layouts that fail until a build program adds a field type |
| `message_loop` | a build program reading each typechecked message and adding a string for each |
| `exists_checks`, `polymorphs`, `overloads` | `#exists` checks, instantiations, procedures sharing a name |
| `run_layout_checks` | one `#run` with a layout check for each of many structs, as generated bindings write them |
| `load_deep`, `load_wide`, `long_file`, `long_body` | a chain of `#load`s, many `#load`s, one long file, one long procedure |

The language-server shapes (`lsp_*`) each run one scripted session: an edit in a long file, hover and definition at every call of a large project, completion in a scope of many names, and an edit in a project whose build program reads every message.

To change a shape, edit `scalegen.SHAPES`: each has a `base` size, a `floor`, a `limit` and a `bound` that says why when the limit is above 1.3.

## Cranelift and the allocation counts

Unoptimized builds are written by Cranelift, a Rust library, unless it cannot build the program; LLVM is C++. The allocation counts see only Rust code, so the `alloc_bytes` and `alloc_blocks` of `build` workloads include Cranelift's allocations but not LLVM's. `instructions` is the cost measure for builds.

A program that uses an intrinsic Cranelift cannot compile is found before any function is compiled and goes to LLVM whole, so it costs what an LLVM build costs. When a workload's build instructions rise, look for a `(fallback: Cranelift does not support ...)` note on the `codegen` line of its `-timings` output first.

## Changing the gate

- Workloads: `workloads()` in `gate.py`. Changing one makes the baseline stale; update it in the same commit.
- Thresholds: `THRESHOLDS`.
- Another platform: add a job on its runner and its baseline entry.

The workflow builds the lazy pair releases ship (`jaic-cli` with `lazy-llvm` and `jaic-backend` with `dynamic`), so the numbers include opening the backend library; its LLVM links dynamically, the archives' statically. Switching from a default `jaic-cli` build makes the baseline stale: run the update workflow once.

Needs a release `jaic`, valgrind (Linux only), `tools/bench/benchgen.py`, the upstream projects (`gate.py --fetch`) and a sandbox (`bwrap` on Linux).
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
from bench import benchgen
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
# Modules imported by a program that uses nothing of them; "none" imports nothing, the floor of the others.
UNUSED_IMPORTS = {
    "none": None,
    "basic": "Basic",
    "file": "File",
    "hash-map": "Extensions/Hash_Map",
    "http": "Extensions/Http",
    "ui": "Extensions/UI",
}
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
# Reviewed upstream projects (tools/bench/gate.py): one entry file each, checked in a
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
    next to its sources and the sandbox allows writes only there. Named after the project folder.
    A project that was not fetched has no directory, and `measure` fails its workload alone."""
    if reason := Sandbox.available():
        raise SystemExit(f"the upstream projects run only in the sandbox, which is unavailable: {reason}")
    out = []
    for entry in entries:
        project, _, inside = entry["path"].partition("/")
        if not (CORPUS / project).is_dir():
            out.append((f"{project}/check", None, inside, [], True))
            continue
        copy = scratch / "corpus" / project / "tree"
        if not copy.exists():
            copy_tree(CORPUS / project, copy)
        entry_file = copy / inside
        out.append((f"{project}/check", entry_file.parent, entry_file.name, ["-check", *entry.get("args", [])], True))
    return out


def unused_import_workloads(scratch: Path):
    """(name, directory, jaic arguments) of a program for each of `UNUSED_IMPORTS`."""
    out = []
    for key, module in UNUSED_IMPORTS.items():
        directory = scratch / f"unused-{key}" / "program"
        directory.mkdir(parents=True)
        line = f'#import "{module}";\n' if module else ""
        (directory / "main.jai").write_text(f"{line}main :: () {{}}\n", encoding="utf-8")
        out.append((f"unused-{key}/check", directory, ["-check"]))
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
    (meta / "main.jai").write_text(READER.replace("%/main.jai", (meta / "program" / "main.jai").as_posix()), encoding='utf-8')
    own = [
        ("hello/check", hello, ["-check"]),
        ("hello/build", hello, ["-exe", str(scratch / "hello-out")]),
        ("gen-2k/check", gens[2000, 1], ["-check"]),
        ("gen-2k/build", gens[2000, 1], ["-exe", str(scratch / "gen2-out")]),
        ("gen-10k/check", gens[10000, 1], ["-check"]),
        ("gen-10k/build", gens[10000, 1], ["-exe", str(scratch / "gen10-out")]),
        # Our own code generator (crates/jaic-direct/src/lib.rs), on the same programs.
        ("hello/build-direct", hello, ["-exe", str(scratch / "hello-direct-out"), "-backend", "direct"]),
        ("gen-2k/build-direct", gens[2000, 1], ["-exe", str(scratch / "gen2-direct-out"), "-backend", "direct"]),
        ("gen-10k/build-direct", gens[10000, 1], ["-exe", str(scratch / "gen10-direct-out"), "-backend", "direct"]),
        ("gen-60k/check", gens[60000, 1], ["-check"]),
        ("gen-60k-8files/check", gens[60000, 8], ["-check"]),
        ("gen-2k/meta", meta, []),
        *unused_import_workloads(scratch),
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
    name, directory, entry, args, sandboxed = workload
    if directory is None:
        raise Failed(f"{name.removesuffix('/check')} is not in {CORPUS}; run python3 tools/bench/gate.py --fetch")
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


def summary(title: str, failing: list[str], table_text: str) -> str:
    """The job summary: what failed first, then every row."""
    lines = [f"## {title}", ""]
    if failing:
        lines += [f"**{len(failing)} failing**", "", *(f"- {line}" for line in failing), ""]
    return "\n".join([*lines, table_text, ""])


def write_summary(title: str, failing: list[str], table_text: str) -> None:
    """Append `summary` to the file GitHub Actions shows for the job, when there is one."""
    if path := os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(path, "a", encoding="utf-8") as handle:
            handle.write(summary(title, failing, table_text))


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
            write_summary(f"Performance gate ({key})", [text.split("\n")[0] for text in failures], "")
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
    write_summary(f"Performance gate ({key})", regressions, report)
    for line in improvements:
        print(f"improved, consider updating the baseline: {line}", file=sys.stderr)
    for line in regressions:
        print(f"REGRESSION {line}", file=sys.stderr)
    if regressions:
        print("If the growth is intended, update the baseline (tools/bench/gate.py).", file=sys.stderr)
    return 1 if regressions else 0


if __name__ == "__main__":
    sys.exit(main())
