#!/usr/bin/env python3
"""Instructions jaic spends on compile-time code, split by what they were spent on.

Usage: python3 tools/bench/comptime_cost.py [--jaic PATH] [--stdlib DIR] [--only NAMES] [--jobs N]
       [--compare FILE] [--json FILE] [--functions N]

Each workload is checked (`-check`) on one thread under valgrind's callgrind, and every instruction is counted in one
part:

- `front end`: parsing, checking and lowering, the compile-time bodies included;
- `making ops`: turning IR into the interpreter's ops (`interp/code`, `interp/inline.rs`);
- `running ops`: the dispatch loop, calls and the interpreter's own services;
- `export`: the compiler interface of metaprograms and the typed code it hands them;
- `native calls`: libraries that compile-time code calls;
- `other`: start-up, statistics and what no part called.

A function every part uses (`memcpy`, the allocator, a hash map) counts for the parts that called it, in proportion to
what each call cost. The micro programs are one loop or one library routine each. The upstream projects run in the
gate's sandbox and come from `python3 tools/bench/gate.py --fetch`. The counts repeat exactly for the same binary.
`--compare` prints the change against an earlier `--json` file. `--functions` lists the functions that cost most.
"""

import argparse
import collections
import concurrent.futures
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from bench.sandbox import Sandbox
from bench.sandbox import environment as sandbox_environment
from bench.workloads import CORPUS, copy_tree, native_libs_dir
from toolkit.cli import add_jaic_argument
from toolkit.repo import ROOT, library_reads, stdlib_env

FLAGS = ["-check", "-serial_parse", "-threads", "1", "-no_color"]
PARTS = ("front end", "making ops", "running ops", "export", "native calls", "other")

MICRO = {
    "integers": """
work :: () -> int {
    total := 1;
    for 1..300000 total = (total * 31 + it) ^ (total >> 7);
    return total;
}
""",
    "arrays": """
work :: () -> int {
    values: [1024] int;
    for * values it.* = it_index;
    total := 0;
    for 1..200 for values total += it;
    return total;
}
""",
    "calls": """
fib :: (n: int) -> int {
    if n < 2 return n;
    return fib(n - 1) + fib(n - 2);
}
work :: () -> int { return fib(22); }
""",
    "printing": """
#import "Basic";
work :: () -> int {
    builder: String_Builder;
    for 1..3000 print_to_builder(*builder, "the item number % of the list is called \\"%\\" here\\n", it, "name");
    text := builder_to_string(*builder);
    return text.count;
}
""",
    "building": """
#import "Basic";
work :: () -> int {
    names: [..] string;
    for 1..2000 array_add(*names, tprint("field_%", it));
    total := 0;
    for names total += it.count;
    return total;
}
""",
}

# (name, folder copied, entry file inside it, extra arguments, from the upstream corpus)
PROJECTS = [
    ("engine-hello", "examples/engine", "games/hello/main.jai", [], False),
    ("engine-showcase", "examples/engine", "games/showcase/build.jai", [], False),
    ("sitegen", "examples/sitegen", "main.jai", [], False),
    ("focus", "focus-editor--focus", "first.jai", [], True),
    ("yield-jai", "sjorsdonkers--yield-jai", "examples/first.jai", [], True),
    ("match-jai", "sjorsdonkers--match-jai", "examples/first.jai", [], True),
    ("jaison", "rluba--jaison", "tests.jai", [], True),
    ("jails", "SogoCZE--Jails", "server/main.jai", ["-import_dir", "../modules"], True),
    ("jai-protobuf", "segcore--jai-protobuf", "tools/protoc-jai.jai", [], True),
]

# The part a function belongs to: the first pattern its name contains. A function of none is shared.
OWNERS = [
    (re.compile(p), part) for p, part in (
        (r"jaic::interp::(code::(build|flow|promote|lower)|inline::)|::make_frame", "making ops"),
        (r"jaic::interp::(native|foreign)", "native calls"),
        (r"jaic::interp::", "running ops"),
        (r"jaic::(build|records?|record_build|sema::code_export)", "export"),
        (r"jaic::(sema|ir|parse_ahead|types|format_string|project|layout)|jaic_syntax::", "front end"),
    )
]


def owner(name: str) -> str | None:
    """The part `name` belongs to, by the earliest path in it: a closure or a generic of another part's type
    names that type later."""
    found = [(match.start(), i, part) for i, (pattern, part) in enumerate(OWNERS) if (match := pattern.search(name))]
    return min(found)[2] if found else None


class Profile:
    """The costs in a callgrind file: each function's own, and what each of its calls cost."""

    def __init__(self, lines):
        self.own = collections.Counter()
        # callee -> caller -> cost of the calls, the callee's callees included
        self.callers = collections.defaultdict(collections.Counter)
        names: dict[str, str] = {}
        function = callee = ""

        def name(text: str) -> str:
            key, _, rest = text.partition(" ")
            if not key.startswith("("):
                return text
            if rest:
                names[key] = rest
            return names[key]

        calling = False
        for line in lines:
            if line.startswith("fn="):
                function = name(line[3:].rstrip("\n"))
            elif line.startswith("cfn="):
                callee = name(line[4:].rstrip("\n"))
            elif line.startswith("calls="):
                calling = True
            elif line[:1] in "0123456789+-*" and line.strip():
                cost = int(line.split()[1])
                if calling:
                    self.callers[callee][function] += cost
                    calling = False
                else:
                    self.own[function] += cost

    def split(self) -> dict[str, int]:
        """The instructions of each part."""
        shares = {f: {part: 1.0} for f in {*self.own, *self.callers} if (part := owner(f))}
        shared = [f for f in {*self.own, *self.callers} if f not in shares]
        # Shared functions call each other, so what their callers are settles over a few rounds.
        for _ in range(30):
            for f in shared:
                calls = {c: n for c, n in self.callers.get(f, {}).items() if c != f}
                total = sum(calls.values())
                mix = collections.Counter()
                for caller, cost in calls.items():
                    for part, share in shares.get(caller, {}).items():
                        mix[part] += share * cost / total
                shares[f] = dict(mix)
        parts = collections.Counter()
        for f, cost in self.own.items():
            for part, share in shares[f].items():
                parts[part] += cost * share
        out = {part: round(parts[part]) for part in PARTS if part != "other"}
        out["other"] = sum(self.own.values()) - sum(out.values())
        return out


def measure(jaic: Path, stdlib: str, scratch: Path, workload, functions: int) -> dict:
    name, folder, entry, args, upstream = workload
    work = scratch / name
    project = work / "project"
    if folder is None:
        project.mkdir(parents=True)
        (project / entry).write_text(MICRO[name.removeprefix("micro-")] + "RESULT :: #run work();\nmain :: () {}\n",
                                     encoding="utf-8")
    else:
        source = (CORPUS if upstream else ROOT) / folder
        if not source.is_dir():
            raise SystemExit(f"{source} is missing: run `python3 tools/bench/gate.py --fetch`")
        copy_tree(source, project)
    profile = work / "callgrind.out"
    reads = [jaic.parent, *library_reads(stdlib)]
    env = {**sandbox_environment(work / "sandbox"), "JAIC_STDLIB": stdlib}
    if native_libs_dir().is_dir():
        reads.append(native_libs_dir())
        env["JAIC_NATIVE_LIBS"] = str(native_libs_dir())
    path = project / entry
    command = ["valgrind", "--tool=callgrind", f"--callgrind-out-file={profile}", str(jaic), path.name, *args, *FLAGS]
    run = subprocess.run(Sandbox(reads=reads, writes=[work]).wrap(command), cwd=path.parent, capture_output=True,
                         text=True, env=env, timeout=3600, encoding="utf-8")
    if run.returncode or not profile.is_file():
        raise SystemExit(f"{name} failed ({run.returncode}):\n{run.stderr[-2000:]}")
    with profile.open(encoding="utf-8") as lines:
        found = Profile(lines)
    result = {"total": sum(found.own.values()), **found.split()}
    if functions:
        result["functions"] = found.own.most_common(functions)
    shutil.rmtree(work)
    return result


def workloads():
    return [(f"micro-{name}", None, "main.jai", [], False) for name in MICRO] + PROJECTS


def report(results: dict, before: dict) -> str:
    """A Markdown table in millions of instructions, each with its change against `before` when that has one."""
    columns = ("total", *PARTS)
    rows = ["| workload | " + " | ".join(columns) + " |", "|---|" + "---:|" * len(columns)]
    for name, result in results.items():
        cells = []
        for column in columns:
            cell = f"{result[column] / 1e6:,.1f}"
            if base := before.get(name, {}).get(column):
                cell += f" ({100 * (result[column] - base) / base:+.1f}%)"
            cells.append(cell)
        rows.append(f"| {name} | " + " | ".join(cells) + " |")
    return "\n".join(rows)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    add_jaic_argument(parser, profile="release")
    parser.add_argument("--stdlib", type=Path, default=Path(stdlib_env()["JAIC_STDLIB"]),
                        help="the standard library to use (default: this checkout's)")
    parser.add_argument("--only", default="", help="workload names, comma-separated")
    parser.add_argument("--jobs", type=int, default=os.cpu_count() or 1, help="workloads measured at once")
    parser.add_argument("--json", type=Path, help="also write the counts to this file")
    parser.add_argument("--compare", type=Path, help="an earlier --json file to show the change against")
    parser.add_argument("--functions", type=int, default=0, help="also list this many functions per workload")
    args = parser.parse_args()
    if shutil.which("valgrind") is None:
        sys.exit("valgrind is not installed (apt install valgrind)")
    if reason := Sandbox.available():
        sys.exit(f"the workloads run only in the sandbox, which is unavailable: {reason}")
    only = set(filter(None, args.only.split(",")))
    chosen = [w for w in workloads() if not only or w[0] in only]
    if unknown := only - {w[0] for w in chosen}:
        sys.exit(f"no workload is named {', '.join(sorted(unknown))}")
    with (tempfile.TemporaryDirectory(prefix="comptime-cost-") as scratch,
          concurrent.futures.ThreadPoolExecutor(args.jobs) as pool):
        found = pool.map(lambda w: measure(args.jaic.resolve(), str(args.stdlib.resolve()), Path(scratch).resolve(), w,
                                           args.functions), chosen)
        results = dict(zip((w[0] for w in chosen), found))
    if args.json:
        args.json.write_text(json.dumps(results, indent=1) + "\n", encoding="utf-8")
    before = json.loads(args.compare.read_text(encoding="utf-8")) if args.compare else {}
    print("Millions of instructions:\n")
    print(report(results, before))
    for name, result in results.items():
        for function, cost in result.get("functions", ()):
            print(f"{name}  {100 * cost / result['total']:5.1f}%  {cost:>14,}  {function[:160]}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
