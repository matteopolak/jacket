#!/usr/bin/env python3
"""What `-debug_compile_time` costs, in instructions (never seconds).

Usage: tools/bench/debug_cost.py --base JAIC_BEFORE [--jaic JAIC_AFTER]

Two questions (docs/maintainers/compiler/compile-time-debugging.md, "Cost when not debugging"):

1. Does a compile that is not debugged execute more instructions than before the debugger existed? The
   same compile (the standard library and a `#run` that loops a million times) is counted under
   valgrind's cachegrind with `--base` and with `--jaic`; the two numbers should agree.
2. How many instructions does a debugged compile of the same loop take, with a breakpoint on the loop's body
   whose condition is never true, against the same compile without a debugger? That is the cost of
   the line check, the hit counter and the condition at each pass.

Needs valgrind (`apt install valgrind`) and release builds of `jaic`: a debug build crashes the interpreter's
page reservation under valgrind.
"""

import argparse
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from bench.gate import parse_instructions
from toolkit.cli import add_jaic_argument
from toolkit.repo import stdlib_env

PASSES = 1_000_000
PROGRAM = f"""#import "Basic";
#import "Math";
#import "String";

count_up :: (limit: s64) -> s64 {{
    total := 0;
    for i: 1..limit {{
        total += i;
    }}
    return total;
}}

TOTAL :: #run count_up({PASSES});

main :: () {{
    print("%\\n", TOTAL);
}}
"""
# The line of `total += i;` above.
BODY = 8
FLAGS = ["-check", "-serial_parse", "-threads", "1", "-no_color"]


def counted(command, scratch, stdin=None, drive=None):
    """The instructions `command` executes under cachegrind; `drive` talks to it over its pipes."""
    wrapped = ["valgrind", "--tool=cachegrind", "--cache-sim=no", "--cachegrind-out-file=/dev/null", *command]
    process = subprocess.Popen(
        wrapped, cwd=scratch, env=stdlib_env(), encoding="utf-8" if drive is None else None, stdin=subprocess.PIPE if drive else None,
        stdout=subprocess.PIPE if drive else subprocess.DEVNULL, stderr=subprocess.PIPE,
    )
    if drive:
        drive(process)
    error = process.communicate()[1]
    error = error.decode() if isinstance(error, bytes) else error
    found = parse_instructions(error)
    if found is None:
        sys.exit(f"no instruction count from {' '.join(command)}:\n{error[-1500:]}")
    return found


def session(source, condition):
    """A client that sets one conditional breakpoint, lets the compile run and then ends the session."""

    def send(process, seq, command, arguments):
        body = json.dumps({"seq": seq, "type": "request", "command": command, "arguments": arguments}).encode()
        process.stdin.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
        process.stdin.flush()

    def read(process):
        header = b""
        while not header.endswith(b"\r\n\r\n"):
            byte = process.stdout.read(1)
            if not byte:
                return None
            header += byte
        return json.loads(process.stdout.read(int(header.split(b":")[1])))

    def drive(process):
        send(process, 1, "initialize", {})
        send(process, 2, "launch", {})
        send(process, 3, "setBreakpoints", {"source": {"path": str(source)}, "breakpoints": [{"line": BODY, "condition": condition}]})
        send(process, 4, "configurationDone", {})
        while (message := read(process)) is not None:
            if message.get("event") == "stopped":
                sys.exit(f"the condition `{condition}` stopped the compile; it must never hold")
            if message.get("event") == "terminated":
                break
        send(process, 5, "disconnect", {})
        process.stdin.close()

    return drive


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    add_jaic_argument(parser, profile="release")
    parser.add_argument("--base", type=Path, required=True, help="a jaic built before the debugger")
    parser.add_argument("--max-per-pass", type=int, default=6000, help="fail when a debugged pass costs more instructions")
    parser.add_argument("--max-growth", type=float, default=0.001, help="fail when a compile that is not debugged grows by more than this share")
    args = parser.parse_args()
    if shutil.which("valgrind") is None:
        sys.exit("debug_cost: valgrind is not installed (apt install valgrind)")
    with tempfile.TemporaryDirectory(prefix="debug-cost-") as scratch:
        scratch = Path(scratch).resolve()
        source = scratch / "loop.jai"
        source.write_text(PROGRAM, encoding="utf-8")
        before = counted([str(args.base.resolve()), str(source), *FLAGS], scratch)
        after = counted([str(args.jaic.resolve()), str(source), *FLAGS], scratch)
        debugged = counted(
            [str(args.jaic.resolve()), str(source), *FLAGS, "-debug_compile_time=stdio"], scratch,
            drive=session(source, f"i == {PASSES + 1}"),
        )
    print(f"not debugged, before the debugger:  {before:>16,} instructions")
    print(f"not debugged, with the debugger:    {after:>16,} instructions  ({after / before - 1:+.2%})")
    print(f"debugged, condition never true:     {debugged:>16,} instructions  ({debugged / after:.1f}x)")
    per_pass = (debugged - after) / PASSES
    print(f"per pass of the loop:               {per_pass:>16,.0f} instructions")
    failures = []
    if after / before - 1 > args.max_growth:
        failures.append(f"a compile that is not debugged grew by {after / before - 1:+.3%}")
    if per_pass > args.max_per_pass:
        failures.append(f"a debugged pass costs {per_pass:,.0f} instructions, more than {args.max_per_pass:,}")
    for failure in failures:
        print(f"debug_cost: {failure}", file=sys.stderr)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
