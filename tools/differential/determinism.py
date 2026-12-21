#!/usr/bin/env python3
"""Check that the compiler's observable output does not depend on threads, unit counts or hash order.

Usage: tools/differential/determinism.py [--jaic PATH] [--jailsp PATH] [--repeat N] [--filter TEXT]
                                          [--jobs N] [--shard K/N] [--no-build] [--no-lsp] [--scramble SEED,...] SET...
Sets: positive (tests/corpus/positive), negative (tests/corpus/negative), regressions
(tests/compiler/regressions), semantics (tests/compiler/semantics) or file paths.

What is compared (tools/differential/determinism.py):

- `check`: `jaic -check` diagnostics (text and order), stdout and exit code across `-parse_threads 1`,
  `-serial_parse`, `-parse_threads 8`, `-threads 1` and the default, each run `--repeat` times, and once per
  `--scramble` seed. Rust's hash maps are seeded per process, so a repeat catches output that follows a map's
  iteration order; a scramble seed (`JAIC_SYM_SCRAMBLE`, `JAIC_ID_SCRAMBLE`, `JAIC_TYPE_SCRAMBLE`,
  `JAIC_PROC_SCRAMBLE`) catches output that follows symbol, syntax-node, type or procedure numbers.
- `build`: for each `-codegen_units N`, the build's diagnostics across the parse settings, repeats and seeds,
  the LLVM IR (`-emit_ir`) and the linked executable's bytes across repeats of the single-threaded build
  (`-threads 1`; other settings may number things differently; the seeds run only this build), and the executable's run output across
  everything (the split changes the objects, never what the program does). Only the sets that compile
  (positive, regressions, semantics).
- `lsp`: one `jailsp` session per run opening each file, plus one per seed; the pushed diagnostics, document
  symbols, semantic tokens, inlay hints and hovers must be equal across runs.

Exit status 1 when any comparison differs.

`tools/differential/determinism.py` compiles the repo's test programs under different thread, parse and codegen-unit settings, several times each, and fails when anything observable differs. It catches output that follows hash-map order, thread scheduling, symbol or node numbering, or the split into code modules.

Only what a user sees has to agree: diagnostics and their order, `-check` output, program behaviour, language-server answers. IR and machine code of a parallel compile may differ between runs; byte-identical artifacts are promised only for `-threads 1`.

```sh
python3 tools/differential/determinism.py --jaic target/release/jaic positive negative regressions semantics
python3 tools/differential/determinism.py --jaic target/release/jaic --scramble 1,2 regressions
```
CI runs the full set with `--scramble 1,2` nightly (`determinism.yml`), split into `--shard`s.

## What is compared

| Check | Compared |
| --- | --- |
| `check` | `jaic -check` under several parse/thread settings and repeats: exit code, stdout, stderr |
| `build` | thread settings x `-codegen_units` 1 and 3 x debug and `-O2 -no_debug_info`: exit code, stdout, stderr |
| `single-threaded bytes` | `-threads 1` repeats: LLVM IR and machine code |
| `run` | the built program's output and exit code under each configuration |
| `lsp` | two `jailsp` sessions: diagnostics, symbols, semantic tokens, inlay hints, hovers |

- **Scramble seeds.** Maps keyed on symbols or node ids hash the number, not the text. `JAIC_SYM_SCRAMBLE=<seed>` and `JAIC_ID_SCRAMBLE=<seed>` shift those numbers (`crates/jaic-syntax/src/knobs.rs`). `JAIC_TYPE_SCRAMBLE=<seed>` does the same for type ids: the type table interns unreachable array types before the first type and before each later one (`Types::scrambled`), so a map or a sort keyed on `TypeId` changes order. `JAIC_PROC_SCRAMBLE=<seed>` does it for procedure ids with placeholder procedure records (`ProcState::next_id`), which every pass over all procedures skips (`ProcState::next_from`). `--scramble` runs one extra pass per seed with all four. Output that changes with the seed sorts by number where it must go by spelling; fix it with an ordered container or a sort on the text.
- **Where to get declaration order.** A scope's `names` map iterates in symbol-number order. Anything a user can see (which error comes first, the order of suggestions, the type table) takes its order from `Scope::declared()`, which lists `(entity, name)` in declaration order. A pass whose result does not depend on the order (an `any`, a sum, a set that is sorted afterwards) can keep iterating the map.
- **Fast guard.** `cargo test -p jaic-cli --test integration symbol_order::` compiles a few programs from `tests/fixtures/symbol-order/` (and the type-table and metaprogramming cases) under three seeds with `-serial_parse` and requires identical output (`test_support::determinism::assert_stable`). Add a program there when a new visible symptom is fixed.
- **Machine code.** Compared byte for byte, except that unoptimized macOS links hash the kept objects (the debug map stores object times).
- **Host addresses.** Compile-time values placed in the program hold compiler memory addresses, so the check normalizes byte-string payloads of `@compiler.global_data.g<id>` globals (`strip_global_data`). LLVM renders bytes as printable characters, hex escapes or escaped backslashes; the matcher accepts all three. It still compares symbol identity, storage layout, alignment and all other globals. `HOST_ADDRESS_CASES` lists programs that do this on purpose and compare only diagnostics.
- A timeout is repeated once. A second timeout fails the run, reported as a timeout and not as a difference in output (a hang under one configuration or seed is a bug). When every run of a case timed out, the failure says it is too slow to compare.

## Adding configurations and sets

- New configuration: add to `PARSE_CONFIGS`, `UNIT_COUNTS` or `LEVELS` (the first entry is the reference).
- New set: add to `SETS` (`BUILDABLE` sets are also built).
- More language-server facts: add requests to `lsp_session`.
- Reproduce a difference with the printed flags; hash-order bugs need several repeats.

## Options and tests

`--jaic`, `--jailsp`, `--repeat` (2), `--filter`, `--jobs`, `--shard K/N`, `--no-lsp`, `--no-build`, `--scramble`.

`tools/differential/test_determinism.py` pins the emitter's global-name format and
the normalization boundary. Run it with
`python3 tools/run_tests.py -p tools/differential/test_determinism.py`. When changing
LLVM symbol naming, update this matcher and the artifact tests together; do not
add affected programs to `HOST_ADDRESS_CASES` just to bypass comparison.
"""

import argparse
import hashlib
import re
import shutil
import json
import subprocess
import sys
import tempfile
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.cli import add_jaic_argument
from toolkit.lsp import Lsp
from toolkit.repo import ROOT, stdlib_env
from stdlib.stdlib_runtime import shard, take_shard

SETS = {
    "positive": ROOT / "tests/corpus/positive",
    "negative": ROOT / "tests/corpus/negative",
    "regressions": ROOT / "tests/compiler/regressions",
    "semantics": ROOT / "tests/compiler/semantics",
}
BUILDABLE = {"positive", "regressions", "semantics"}

# The parse settings every output must agree across; the first is the reference.
PARSE_CONFIGS = [
    ["-parse_threads", "1"],
    ["-serial_parse"],
    ["-parse_threads", "8"],
    ["-threads", "1"],
    [],
]
UNIT_COUNTS = ["1", "3"]
# The debug map of a linked macOS executable holds its objects' modification times, so the optimized
# build (which deletes its objects) is linked without debug info; the default build is compared by its kept objects.
LEVELS = [[], ["-O2", "-no_debug_info"]]
# The setting whose builds must be byte-identical from run to run; under the others, symbol and node
# numbers follow thread timing, which may reorder the IR without changing what the program does.
SINGLE_THREADED = ["-threads", "1"]
BUILD_CONFIGS = [SINGLE_THREADED, ["-parse_threads", "8"], []]
TIMEOUT = 120
# Programs whose output holds a host address by design (a pointer the compile-time interpreter returned is
# written into the program); their IR legitimately differs between runs, so only their diagnostics are compared.
# Programs that merely keep compile-time data (code values, node lists) in a global are found by the IR instead
# (`strip_global_data`), so they need not be listed.
HOST_ADDRESS_CASES = {"ctdata-opaque-pointer.jai", "rules-compiler-module.jai"}


def scrambled(seed: str | None) -> dict:
    """The environment for a run under a scramble seed (none: the plain environment)."""
    env = stdlib_env()
    if seed is not None:
        env = {**env, "JAIC_SYM_SCRAMBLE": seed, "JAIC_ID_SCRAMBLE": seed, "JAIC_TYPE_SCRAMBLE": seed,
               "JAIC_PROC_SCRAMBLE": seed}
    return env


class TimedOut:
    """What `run` returns for a command that timed out twice. A class of its own, so no real result (a tuple of
    exit code and output) can be taken for it."""

    def __repr__(self):
        return "timed out"


TIMED_OUT = TimedOut()


def run(argv, cwd, timeout=TIMEOUT, seed=None):
    """(exit code, stdout, stderr) of a command; a timeout is reported as a result, not raised."""
    for attempt in range(2):
        try:
            p = subprocess.run(argv, cwd=cwd, capture_output=True, env=scrambled(seed), timeout=timeout)
        except subprocess.TimeoutExpired:
            # A loaded CI machine can stall one process (macOS holds an aborting process while it reports the
            # crash); a program that hangs again is reported.
            continue
        return (p.returncode, p.stdout, p.stderr)
    return TIMED_OUT


GLOBAL_DATA = re.compile(rb"^@compiler\.global_data\.g\d+ = .*$", re.MULTILINE)
BYTE_LITERAL = re.compile(rb'c"(?:\\[0-9A-Fa-f]{2}|\\\\|[^"\\])*"')


def strip_global_data(ir: bytes) -> bytes:
    """The IR without the contents of `@compiler.global_data.*`: compile-time values placed in the program
    (a `Code` or a node list the metaprogram built) hold addresses of the compiler's own memory, which differ
    from process to process. Symbol identity, storage layout and alignment remain checked."""
    return GLOBAL_DATA.sub(lambda match: BYTE_LITERAL.sub(b'c"<host-data>"', match.group()), ir)


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()[:16]


class Report:
    def __init__(self):
        self.lock = threading.Lock()
        self.failures: list[str] = []
        self.timeouts = 0
        self.checked = 0

    def compare(self, label: str, results: list[tuple[str, object]]):
        """`results` are (config, value) pairs; they must all equal the first. A run that timed out is a failure
        of its own kind: reported as a timeout, not as a difference in output. When every run timed out the case is
        too slow to compare."""
        with self.lock:
            self.checked += 1
        timed_out = [name for name, value in results if isinstance(value, TimedOut)]
        if timed_out:
            if len(timed_out) == len(results):
                message = f"{label}: too slow to compare: every run timed out"
            else:
                message = f"{label}: timeout: `{'`, `'.join(timed_out)}` did not finish while the others did"
            with self.lock:
                self.failures.append(message)
                self.timeouts += 1
            return
        first_name, first = results[0]
        for name, value in results[1:]:
            if value != first:
                with self.lock:
                    self.failures.append(f"{label}: `{name}` differs from `{first_name}`\n{describe(first, value)}")
                return


def window(x: str, y: str, width: int = 600) -> tuple[str, str]:
    """The parts of `x` and `y` around their first difference, so a long output shows where it changed.

    >>> window("a" * 1000 + "b", "a" * 1000 + "c", 10)
    ('...aaaaab', '...aaaaac')
    """
    start = next((i for i, (p, q) in enumerate(zip(x, y)) if p != q), min(len(x), len(y)))
    begin = max(0, start - width // 2)
    prefix = "..." if begin else ""
    return prefix + x[begin:begin + width], prefix + y[begin:begin + width]


def describe(a, b) -> str:
    if isinstance(a, tuple) and isinstance(b, tuple):
        lines = []
        for i, (x, y) in enumerate(zip(a, b)):
            if x != y:
                sx = x.decode(errors="replace") if isinstance(x, bytes) else str(x)
                sy = y.decode(errors="replace") if isinstance(y, bytes) else str(y)
                wx, wy = window(sx, sy)
                lines.append(f"  field {i}:\n    - {wx!r}\n    + {wy!r}")
        return "\n".join(lines)
    wa, wb = window(str(a), str(b))
    return f"  {wa!r}\n  {wb!r}"


def runs(repeat: int, seeds: list[str]):
    """(label, seed) for each run of one configuration: `repeat` plain runs, then one per seed."""
    return [(f"run {i + 1}", None) for i in range(repeat)] + [(f"seed {seed}", seed) for seed in seeds]


def check_case(jaic, path: Path, repeat: int, seeds: list[str], report: Report):
    results = []
    for config in PARSE_CONFIGS:
        for label, seed in runs(repeat, seeds):
            argv = [jaic, "-check", "-no_color", path.name, *config]
            results.append((f"{' '.join(config) or 'default'} {label}", run(argv, path.parent, seed=seed)))
    report.compare(f"check {path.name}", results)


def build_case(jaic, path: Path, repeat: int, seeds: list[str], report: Report):
    outputs = []  # (build, run output) for the cross-unit comparison
    with tempfile.TemporaryDirectory(prefix="determinism-") as scratch:
        scratch = Path(scratch)
        # The same names in every build: the output path ends up inside the executable.
        exe, ll, kept = scratch / "program", scratch / "program.ll", scratch / ".build"
        for level in LEVELS:
            for units in UNIT_COUNTS:
                builds, single = [], []
                for config in BUILD_CONFIGS:
                    # The seeds go after numbering-order bugs; the single-threaded build's IR and bytes show them.
                    for label, seed in runs(repeat, seeds if config == SINGLE_THREADED else []):
                        exe.unlink(missing_ok=True)
                        for unit in scratch.glob(f"{ll.stem}*.ll"):
                            unit.unlink()
                        shutil.rmtree(kept, ignore_errors=True)
                        argv = [jaic, path.name, "-no_color", "-exe", exe, "-emit_ir", ll, "-codegen_units", units, *config, *level]
                        built = run(argv, path.parent, seed=seed)
                        name = f"{' '.join(level)} -codegen_units {units} {' '.join(config) or 'default'} {label}"
                        builds.append((name, built))
                        if config == SINGLE_THREADED and seed is None:
                            # An unoptimized macOS executable carries its objects' modification times in the
                            # debug map and keeps the objects (`.build/`): compare those instead of the link.
                            objects = sorted(kept.glob("*.o")) if kept.is_dir() else []
                            linked = b"".join(o.read_bytes() for o in objects) if objects else (exe.read_bytes() if exe.exists() else b"")
                            # A divided build writes one IR file per unit (`program.1.ll`...), and
                            # compile-time data can sit in any of them.
                            ir = b"".join(unit.read_bytes() for unit in sorted(scratch.glob(f"{ll.stem}*.ll")))
                            single.append((name, (digest(strip_global_data(ir)), digest(linked), digest(ir))))
                        if exe.exists() and (label == "run 1" or seed is not None):
                            outputs.append((name, run([exe], scratch, timeout=20)))
                report.compare(f"build {path.name}", builds)
                if len({raw for _, (_, _, raw) in single}) > 1:
                    # Only compile-time addresses in global data differ (the rest of the IR is equal, or the
                    # comparison below fails on it): the machine code holds them too, so it cannot be compared.
                    single = [(name, (ir, "", "")) for name, (ir, _, _) in single]
                else:
                    single = [(name, (ir, linked, "")) for name, (ir, linked, _) in single]
                report.compare(f"single-threaded bytes {path.name}", single)
        if outputs:
            report.compare(f"run {path.name}", outputs)


# The language server


def lsp_session(jailsp, path: Path, seed=None) -> str:
    """Everything the checks compare for one document, as canonical JSON."""
    text = path.read_text(errors="replace", encoding="utf-8")
    uri = path.resolve().as_uri()
    client = Lsp(jailsp, path.parent, scrambled(seed))
    try:
        client.request("initialize", {"processId": None, "rootUri": path.parent.resolve().as_uri(), "capabilities": {}})
        client.notify("initialized", {})
        client.notify("textDocument/didOpen", {"textDocument": {"uri": uri, "languageId": "jai", "version": 1, "text": text}})
        document = {"textDocument": {"uri": uri}}
        lines = text.split("\n")
        answers = {"diagnostics": client.diagnostics(uri)}
        answers["symbols"] = client.request("textDocument/documentSymbol", document)
        answers["tokens"] = client.request("textDocument/semanticTokens/full", document)
        answers["hints"] = client.request(
            "textDocument/inlayHint", {**document, "range": {"start": {"line": 0, "character": 0}, "end": {"line": len(lines), "character": 0}}}
        )
        hovers = []
        for number, line in enumerate(lines[:400]):
            column = len(line) - len(line.lstrip())
            if line.strip():
                hovers.append(client.request("textDocument/hover", {**document, "position": {"line": number, "character": column + 1}}))
        answers["hovers"] = hovers
        if path.name in HOST_ADDRESS_CASES:
            # The hints show the pointer the compile-time interpreter returned.
            del answers["hints"]
        return json.dumps(answers, sort_keys=True)
    finally:
        client.close()


def lsp_case(jailsp, path: Path, repeat: int, seeds: list[str], report: Report):
    sessions = []
    for label, seed in runs(max(repeat, 2), seeds):
        try:
            sessions.append((label, (lsp_session(jailsp, path, seed),)))
        except Exception as error:  # a crash or timeout in one session is itself a difference
            sessions.append((label, (f"failed: {error!r}",)))
    report.compare(f"lsp {path.name}", sessions)


# The driver


def collect(names, name_filter):
    cases = []
    for name in names:
        if name in SETS:
            for p in sorted(SETS[name].glob("*.jai")):
                cases.append((name, p))
        else:
            cases.append(("path", Path(name).resolve()))
    return [(s, p) for s, p in cases if not name_filter or name_filter in p.name]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    add_jaic_argument(parser, profile="release")
    parser.add_argument("--jailsp", type=Path, default=None, help="the language server (default: next to --jaic)")
    parser.add_argument("--repeat", type=int, default=2, help="runs per configuration")
    parser.add_argument("--filter", default="", help="only files whose name contains this")
    parser.add_argument("--jobs", type=int, default=2)
    parser.add_argument("--no-lsp", action="store_true")
    parser.add_argument("--no-build", action="store_true")
    parser.add_argument("--scramble", default="", metavar="SEED,...",
                        help="also run every configuration once under each of these scramble seeds")
    parser.add_argument("--shard", type=shard, default=(1, 1), metavar="K/N", help="run only the K-th of N parts of the files")
    parser.add_argument("sets", nargs="+")
    args = parser.parse_args()
    jaic = args.jaic.resolve()
    jailsp = (args.jailsp or jaic.with_name("jailsp" + jaic.suffix)).resolve()
    report = Report()
    cases = take_shard(collect(args.sets, args.filter), args.shard)
    seeds = [s for s in args.scramble.split(",") if s]

    started, finished, progress = time.monotonic(), [0], threading.Lock()

    def work(item):
        which, path = item
        begun = time.monotonic()
        check_case(jaic, path, args.repeat, seeds, report)
        if not args.no_build and which in BUILDABLE | {"path"} and path.name not in HOST_ADDRESS_CASES:
            build_case(jaic, path, args.repeat, seeds, report)
        if not args.no_lsp:
            lsp_case(jailsp, path, args.repeat, seeds, report)
        with progress:
            finished[0] += 1
            elapsed = time.monotonic() - started
            print(f"[{finished[0]}/{len(cases)}] {which}/{path.name} {time.monotonic() - begun:.0f} s ({elapsed / 60:.0f} min)", file=sys.stderr, flush=True)

    with ThreadPoolExecutor(args.jobs) as pool:
        list(pool.map(work, cases))
    print(f"{len(cases)} files, {report.checked} comparisons, {len(report.failures)} failures "
          f"({report.timeouts} of them timeouts)", file=sys.stderr)
    for failure in report.failures:
        print(failure)
    return 1 if report.failures else 0


if __name__ == "__main__":
    sys.exit(main())
