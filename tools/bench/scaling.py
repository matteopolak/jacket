#!/usr/bin/env python3
"""Fail when a compile or language-server shape costs more than linearly more as its input grows.

Usage: tools/bench/scaling.py [--jaic PATH] [--session PATH] [--no-lsp] [--counter valgrind|perf] [--shape NAME ...]
                              [--jobs N] [--list]

`gate.py` compares fixed workloads with a baseline, where a quadratic term at a small size looks like noise.
Here each shape of `tools/bench/scalegen.py` (and the language-server scenarios of `lsp_scaling.py`) runs at sizes N,
2N, 4N and 8N, plus a floor size whose cost is the fixed part (standard library, start-up). The instructions
executed are counted (valgrind's cachegrind, or `perf stat` with `--counter perf`), so the numbers do not move
with the machine. The exponent is the least-squares slope of log(cost - floor cost) against log(size - floor
size); a shape fails when it exceeds its limit (1.3 unless the shape says why not). Explained in
tools/bench/gate.py.
"""

from __future__ import annotations

import argparse
import math
import os
import re
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from bench import scalegen
from bench.gate import FLAGS, IREFS, write_summary
from toolkit.cli import add_jaic_argument
from toolkit.repo import ROOT, cargo_binary

PERF = re.compile(r"^([\d,]+),,instructions", re.M)
# A shape whose largest size adds less than this share of the floor's cost to it measures nothing: its sizes
# are too small for the fit to mean anything.
MIN_SIGNAL = 0.25
# Seconds one run may take, so a shape that stops terminating fails instead of hanging the job.
TIMEOUT = 600


class Unavailable(Exception):
    """A counter the run asked for is missing."""


def counter_command(counter: str) -> list[str]:
    """The command words that prefix a program to count the instructions it executes."""
    if shutil.which(counter if counter == "valgrind" else "perf") is None:
        hint = "apt install valgrind" if counter == "valgrind" else "install linux-tools; needs perf_event_paranoid <= 1"
        raise Unavailable(f"--counter {counter}: `{'valgrind' if counter == 'valgrind' else 'perf'}` is not installed ({hint})")
    if counter == "valgrind":
        return ["valgrind", "--tool=cachegrind", "--cache-sim=no", "--cachegrind-out-file=/dev/null"]
    return ["perf", "stat", "-x,", "-e", "instructions:u", "--"]


def parse_count(counter: str, stderr: str) -> int | None:
    if counter == "valgrind":
        match = IREFS.search(stderr)
    else:
        match = PERF.search(stderr)
    return int(match.group(1).replace(",", "")) if match else None


def count_instructions(counter: str, command: list[str], cwd: Path, env: dict) -> int:
    try:
        run = subprocess.run([*counter_command(counter), *command], cwd=cwd, capture_output=True, text=True, env=env,
                             timeout=TIMEOUT, encoding="utf-8")
    except subprocess.TimeoutExpired:
        raise RuntimeError(f"{' '.join(command)} in {cwd} ran past {TIMEOUT} s; a size this small should finish in seconds")
    found = parse_count(counter, run.stderr)
    if run.returncode or found is None:
        raise RuntimeError(f"{' '.join(command)} in {cwd} failed ({run.returncode}):\n{run.stderr[-2000:]}")
    return found


def fit_exponent(points: list[tuple[int, int]], floor: tuple[int, int]) -> float:
    """The slope of log(cost - floor cost) over log(size - floor size), by least squares, for (size, cost) points."""
    xs, ys = [], []
    for size, cost in points:
        if size > floor[0] and cost > floor[1]:
            xs.append(math.log(size - floor[0]))
            ys.append(math.log(cost - floor[1]))
    if len(xs) < 2:
        raise ValueError("fewer than two sizes cost more than the floor; the sizes are too small to measure")
    mx, my = sum(xs) / len(xs), sum(ys) / len(ys)
    return sum((x - mx) * (y - my) for x, y in zip(xs, ys)) / sum((x - mx) ** 2 for x in xs)


def last_step_exponent(points: list[tuple[int, int]], floor: tuple[int, int]) -> float:
    """The exponent between the two largest sizes alone, which a term that only matters late shows first."""
    (s1, c1), (s2, c2) = points[-2], points[-1]
    return math.log((c2 - floor[1]) / (c1 - floor[1])) / math.log((s2 - floor[0]) / (s1 - floor[0]))


@dataclass
class Result:
    name: str
    limit: float
    why: str
    points: list[tuple[int, int]]
    floor: tuple[int, int]
    exponent: float | None = None
    last: float | None = None
    error: str | None = None

    @property
    def failed(self) -> bool:
        return self.error is not None or self.exponent is None or self.exponent > self.limit

    def line(self) -> str:
        if self.error:
            return f"{self.name}: {self.error}"
        costs = ", ".join(f"{size}: {cost / 1e6:,.1f}M" for size, cost in self.points)
        return (f"{self.name}: exponent {self.exponent:.2f} (last step {self.last:.2f}, limit {self.limit:.2f}); "
                f"floor {self.floor[1] / 1e6:,.1f}M at {self.floor[0]}; {costs}")


def judge(name: str, limit: float, why: str, floor: tuple[int, int], points: list[tuple[int, int]]) -> Result:
    result = Result(name, limit, why, points, floor)
    if points[-1][1] < floor[1] * (1 + MIN_SIGNAL):
        result.error = (f"the largest size costs {points[-1][1] / floor[1] - 1:.0%} more than the floor "
                        f"({MIN_SIGNAL:.0%} needed); raise its sizes")
        return result
    try:
        result.exponent = fit_exponent(points, floor)
        result.last = last_step_exponent(points, floor)
    except (ValueError, ZeroDivisionError) as error:
        result.error = str(error)
    return result


def jobs_for(jaic: Path, session: Path, stdlib: Path, scratch: Path, shapes, counter: str):
    """(shape, size, run) triples, where run() counts the instructions of one compile or editor session of that size."""
    jobs = []
    env = dict(os.environ, JAIC_STDLIB=str(stdlib.resolve()))
    for shape in shapes:
        for size in [shape.floor, *shape.sizes()]:
            directory = scratch / f"{shape.name}-{size}"
            entry = scalegen.write(shape, size, directory)
            if shape.scenario:
                line = shape.line(shape.make(size))
                command = [str(session.resolve()), shape.scenario, str(directory), str(entry), str(line),
                           "--stdlib", env["JAIC_STDLIB"]]
            else:
                command = [str(jaic.resolve()), entry.name, *shape.args, *FLAGS]
            jobs.append((shape, size, (lambda c=command, d=directory: count_instructions(counter, c, d, env))))
    return jobs


def run_jobs(jobs, workers: int):
    with ThreadPoolExecutor(max_workers=workers) as pool:
        futures = [(shape, size, pool.submit(run)) for shape, size, run in jobs]
        measured: dict[str, dict[int, int | str]] = {}
        for shape, size, future in futures:
            try:
                measured.setdefault(shape.name, {})[size] = future.result()
            except RuntimeError as error:
                measured.setdefault(shape.name, {})[size] = str(error)
    return measured


def results_for(shapes, measured) -> list[Result]:
    results = []
    for shape in shapes:
        counts = measured[shape.name]
        failures = [value for value in counts.values() if isinstance(value, str)]
        if failures:
            result = Result(shape.name, shape.limit, shape.why, [], (shape.floor, 0))
            result.error = failures[0]
            results.append(result)
            continue
        points = [(size, counts[size]) for size in shape.sizes()]
        results.append(judge(shape.name, shape.limit, shape.why, (shape.floor, counts[shape.floor]), points))
    return results


def table_of(results: list[Result]) -> str:
    rows = ["| shape | exponent | last step | limit | floor | largest |\n|---|---:|---:|---:|---:|---:|"]
    for r in results:
        if r.error:
            rows.append(f"| {r.name} | error | | {r.limit} | | |")
        else:
            rows.append(f"| {r.name} | {r.exponent:.2f} | {r.last:.2f} | {r.limit:.2f} | {r.floor[1] / 1e6:,.0f}M | "
                        f"{r.points[-1][1] / 1e6:,.0f}M |")
    return "\n".join(rows)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    add_jaic_argument(parser, profile="release")
    parser.add_argument("--session", type=Path, default=cargo_binary("examples/lsp_scaling", "release"),
                        help="the lsp_scaling example (cargo build --release -p jai-language-server --example lsp_scaling)")
    parser.add_argument("--stdlib", type=Path, default=ROOT / "stdlib", help="the standard library that goes with --jaic")
    parser.add_argument("--no-lsp", action="store_true", help="skip the language-server shapes")
    parser.add_argument("--counter", choices=["valgrind", "perf"], default="valgrind",
                        help="how instructions are counted (perf needs perf_event_paranoid <= 1)")
    parser.add_argument("--shape", action="append", default=[], help="run only this shape (repeatable)")
    parser.add_argument("--jobs", type=int, default=4, help="compiles run at once")
    parser.add_argument("-v", "--verbose", action="store_true", help="print every size's cost")
    parser.add_argument("--list", action="store_true", help="list the shapes and exit")
    args = parser.parse_args()
    shapes = [scalegen.BY_NAME[name] for name in args.shape] if args.shape else scalegen.SHAPES
    if args.no_lsp:
        shapes = [shape for shape in shapes if not shape.scenario]
    if args.list:
        for shape in scalegen.SHAPES:
            print(f"{shape.name}: sizes {shape.sizes()}, limit {shape.limit}: {shape.why}")
            if shape.bound:
                print(f"    limit above {scalegen.DEFAULT_LIMIT}: {shape.bound}")
        return 0
    try:
        counter_command(args.counter)
    except Unavailable as error:
        raise SystemExit(str(error))
    if any(shape.scenario for shape in shapes) and not args.session.is_file():
        raise SystemExit(f"{args.session} not found; build it with cargo build --release -p jai-language-server "
                         "--example lsp_scaling, or pass --no-lsp")
    with tempfile.TemporaryDirectory(prefix="scaling-") as scratch:
        measured = run_jobs(jobs_for(args.jaic, args.session, args.stdlib, Path(scratch).resolve(), shapes, args.counter), args.jobs)
    results = results_for(shapes, measured)
    table = table_of(results)
    print(table)
    if args.verbose:
        for r in results:
            print(r.line())
    failed = [r for r in results if r.failed]
    for r in failed:
        print(f"SCALING {r.line()}\n  guards: {r.why}", file=sys.stderr)
    write_summary("Scaling", [r.line() for r in failed], table)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
