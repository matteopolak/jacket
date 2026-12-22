#!/usr/bin/env python3
"""Differential testing: run each program through every jaic backend and require the same result.

Usage: tools/differential/jaic_diff.py [--backends LIST] [--wasm BUNDLE] SET...
Sets: corpus (tests/corpus/positive cases with a runtime expectation), stdlib (reviewed positive contracts), regressions (independent compiler/Extensions/ABI/graphics),
gen:SEED:COUNT (COUNT programs from tools/differential/jaigen.py starting at
SEED; reproduce one with `tools/differential/jaigen.py SEED`), features:SEED:COUNT (the same from
tools/differential/jaigen_features.py), or file paths.

Backends:
  interp     `jaic -interp`: the interpreter on the host OS
  native     `jaic` (its unoptimized default, `direct` with its LLVM fallback) and run the executable
  native-O2  `jaic -O2` (LLVM)
  native-direct  `jaic -backend direct` (our own code generator, crates/jaic-direct/src/lib.rs) and run the
             executable; a program it refuses by name ("direct does not support ...") is a skip; only when asked for
  native-llvm  `jaic -backend llvm` (unoptimized LLVM) and run the executable; only when asked for
  arm64-llvm, arm64-direct  the same and `-backend direct` for arm64 Linux, run under qemu-aarch64 (natively on an
             arm64 host); only when asked for
  wasm       the browser engine (crates/jai-wasm in node, tools/differential/jaic_diff_wasm.ts): the interpreter compiled
             to wasm32, target OS .WASM, sandboxed host
  wasm-native  `jaic -os wasm -backend llvm` (wasm64 with Wasi_Runtime) run by node's WASI
             (tools/wasi_run.ts)
  wasm-native-direct  the same through `-backend direct`; what it refuses by name is a skip
  wasm32-native, wasm32-native-direct  the two with `-target wasm32-wasi`
             The four wasm-native backends run only when asked for; they need node 24, and LLVM's
             need wasm-ld.

A result is (status, stdout, stderr). Status is `exit N` or `runtime error` (an interpreter runtime error,
a native trap or signal: the backends report these differently, so only the fact is compared). stdout must
match exactly; stderr must match when every backend exited normally. A backend whose compile fails while
another's succeeds is a disagreement, except that a backend may decline a program it cannot run
(see `unsupported` below); those are reported as skips, not passes.
"""

import argparse
import json
import platform
import re
import select
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT
from toolkit.cli import add_jaic_argument

from differential import jaic_sweep as sweep

# Backends that build a WASI module, with the flags that choose its target and code generator.
WASM_BUILDS = {
    "wasm-native": ["-os", "wasm", "-backend", "llvm"],
    "wasm-native-direct": ["-os", "wasm", "-backend", "direct"],
    "wasm32-native": ["-target", "wasm32-wasi", "-backend", "llvm"],
    "wasm32-native-direct": ["-target", "wasm32-wasi", "-backend", "direct"],
}
# Backends that build for arm64 Linux, with the flags that choose the target and code generator.
ARM64_BUILDS = {
    "arm64-llvm": ["-target", "aarch64-linux-gnu", "-backend", "llvm"],
    "arm64-direct": ["-target", "aarch64-linux-gnu", "-backend", "direct"],
}
# Code generators chosen by flag, run like any native build.
NATIVE_BUILDS = {"native-llvm": ["-backend", "llvm"], "native-direct": ["-backend", "direct"], **ARM64_BUILDS}
ALL_BACKENDS = ["interp", "native", "native-O2", "wasm", *NATIVE_BUILDS, *WASM_BUILDS]
# Those whose modules are wasm64, and a module with what they use that older nodes lack: a
# 64-bit table and a 64-bit memory.
WASM64_BUILDS = [name for name, flags in WASM_BUILDS.items() if "-os" in flags]
WASM64_PROBE = [0, 97, 115, 109, 1, 0, 0, 0, 4, 4, 1, 112, 4, 0, 5, 3, 1, 4, 1]
# The backends run only when `--backends` names them.
ON_REQUEST = [*NATIVE_BUILDS, *WASM_BUILDS]

# Diagnostic codes (`DiagnosticKind::code` in crates/jaic-syntax/src/source.rs) with which the wasm engine
# says a program needs something the sandbox lacks: they mean "cannot run here", never "ran
# differently". `unavailable` is a foreign procedure no library there provides; `unknown-library`
# a library declared only for other targets.
WASM_UNSUPPORTED = {"unavailable", "unknown-library"}


# Programs whose output legitimately differs between targets. Only their status (exit code or
# runtime error) is compared. Keep this list short: each entry needs a reason a reviewer can check.
OUTPUT_VARIES: dict[str, str] = {}

# A native build of a program whose `main` calls a `#compiler` primitive stops with this message:
# those primitives (the Bindings_Generator's libclang bridge, for one) exist only inside the compiler.
# A compile warning (with its source line, note and help) in a host backend's stderr: the wasm engine
# reports warnings as diagnostics, not as program output, so they are left out of the comparison.
COMPILE_WARNING = re.compile(r"^\S+:\d+:\d+: warning(?:\[[a-z0-9-]+\])?: .*(?:\n(?!\n).*)*(?:\n\n|\n?\Z)", re.MULTILINE)
COMPILE_TIME_ONLY = "is a compiler primitive; it runs only at compile time"


# A program that asks whether it runs in the browser (`OS == .WASM`) may skip work there, so its
# output on wasm can differ by design; target-aware programs may omit processes, native libraries and
# windows this way. For such a program only the wasm status is compared.
TARGET_AWARE = re.compile(r"\.WASM\b")


class Case:
    def __init__(self, cid, path, root=None, args=(), skip=None, must_exit=False):
        # A generated program with no deliberate trap: stopping with a run-time error everywhere is a
        # mistake of the generator or of the front end, not agreement.
        self.must_exit = must_exit
        self.id, self.path = cid, Path(path)
        # Workspace root for the wasm backend: every text file below it is visible to the program.
        self.root = Path(root) if root else self.path.parent
        self.args = list(args)
        self.skip = dict(skip or {})  # backend -> reason
        try:
            self.target_aware = bool(TARGET_AWARE.search(self.path.read_text(errors="replace", encoding="utf-8")))
        except OSError:
            self.target_aware = False


def cases(name, gen_dir, gen_size=1.0):
    if name == "corpus":
        m = json.loads((ROOT / "tests/corpus/manifest.json").read_text(encoding="utf-8"))
        for c in m["cases"]:
            if "runtime" in c:
                yield Case(c["id"], ROOT / "tests/corpus" / c["source"])
    elif name == "regressions":
        from stdlib.stdlib_runtime import host_platform
        from stdlib.stdlib_test_catalog import unavailable_reason, validated_entries

        for c in validated_entries():
            # A program written for another CPU or OS (x86-64 `asm`) does not compile here on any backend.
            if c["family"] != "compiler" or unavailable_reason(c, "native", host_platform()):
                continue
            # Expected compiler rejections have precise diagnostic expectations in the runtime runner.
            # Differential execution compares successful/runtime-fault programs only.
            if c.get("mode") == "check-fail" or "error_contains" in c or c.get("interpreter_only"):
                continue
            yield Case(c["id"], c["path"], ROOT / "tests/compiler/regressions")
    elif name.startswith("gen:"):
        _, seed, count = (name.split(":") + ["1"])[:3]
        import jaigen
        for s in range(int(seed), int(seed) + int(count)):
            d = gen_dir / f"gen-{s}"
            d.mkdir(parents=True, exist_ok=True)
            (d / "main.jai").write_text(jaigen.generate(s, gen_size), encoding="utf-8")
            yield Case(f"gen-{s}", d / "main.jai")
    elif name.startswith("features:"):
        _, seed, count = (name.split(":") + ["1"])[:3]
        import jaigen_features
        for s in range(int(seed), int(seed) + int(count)):
            d = gen_dir / f"features-{s}"
            d.mkdir(parents=True, exist_ok=True)
            text = jaigen_features.generate(s)
            (d / "main.jai").write_text(text, encoding="utf-8")
            # Module "Thread" rejects WebAssembly targets.
            skip = {b: "no threads on wasm" for b in ["wasm", *WASM_BUILDS]} if '#import "Thread";' in text else None
            yield Case(f"features-{s}", d / "main.jai", skip=skip, must_exit="run_traps" not in text)
    else:
        p = Path(name).resolve()
        yield Case(p.stem, p)


class Result:
    def __init__(self, status, stdout="", stderr="", note=""):
        self.status, self.stdout, self.stderr, self.note = status, stdout, stderr, note

    def key(self, with_stderr, with_output=True):
        if not with_output:
            return self.status
        return (self.status, self.stdout, self.stderr if with_stderr else None)


def runtime_error_text(err):
    # A native runtime check stops the program with `file:line: error: message` and exit status 1;
    # the interpreter says `runtime error`, and its location carries a column.
    return ("runtime error" in err or "panic" in err.lower() or "wasm trap" in err
            or re.search(r"(^|\n)\S+:\d+: error: ", err) is not None)


class WasmPool:
    """One node process per worker thread, restarted after a timeout or a crash of the driver."""

    def __init__(self, bundle, timeout):
        self.bundle, self.timeout = bundle, timeout
        self.local = threading.local()

    def proc(self):
        p = getattr(self.local, "proc", None)
        if p is None or p.poll() is not None:
            p = subprocess.Popen(["node", "--stack-size=4000", str(ROOT / "tools/differential/jaic_diff_wasm.ts"), str(self.bundle)],
                                 stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, encoding="utf-8")
            self.local.proc = p
        return p

    def kill(self):
        p = getattr(self.local, "proc", None)
        if p:
            p.kill()
            p.wait()
            self.local.proc = None

    def run(self, case):
        p = self.proc()
        request = {"root": str(case.root), "main": str(case.path.relative_to(case.root))}
        p.stdin.write(json.dumps(request) + "\n")
        p.stdin.flush()
        ready, _, _ = select.select([p.stdout], [], [], self.timeout)
        if not ready:
            self.kill()
            return Result("timeout")
        line = p.stdout.readline()
        if not line:
            self.kill()
            return Result("crash", note="wasm driver exited")
        r = json.loads(line)
        if r.get("crash"):
            return Result("crash", note=r["crash"][:300])
        errors = [d for d in r["diagnostics"] if d["severity"] == "error"]
        if r["exitCode"] is None or errors:
            text = "\n".join(f"{d['file']}:{d['line']}: {d['message']}" for d in errors) or r["stderr"]
            codes = {d.get("code") for d in errors}
            if codes & WASM_UNSUPPORTED:
                return Result("unsupported", note=text.splitlines()[0][:200])
            # A stdlib module that rejects the target with `#assert` (stb_image needs a native C library).
            if any(d["file"].startswith("/stdlib/") and d.get("code") == "static-assert" for d in errors):
                return Result("unsupported", note=f"{errors[0]['file']}: the module does not support the WASM target")
            # The sandbox file system holds the workspace and the stdlib, nothing else from the repository:
            # a `#load` of another file fails to compile, and File's procedures log that they could not
            # open it (the program's own output, so its wording).
            if "missing-file" in codes:
                return Result("missing-file", r["stdout"], r["stderr"], note=f"{text.splitlines()[0][:200]} (not in the sandbox)")
            if missing := re.search(r"Unable to open '([^']*)'", r["stderr"]):
                return Result("missing-file", r["stdout"], r["stderr"], note=f"no {missing.group(1)} in the sandbox")
            # The engine reports a trap in the running program as an error diagnostic and no exit
            # code; its output up to the trap is the program's, as on the other backends.
            if r["exitCode"] is None and "runtime-error" not in codes:
                return Result("compile error", note=text[:300])
            return Result("runtime error", r["stdout"], r["stderr"], note=text[:300])
        return Result(f"exit {r['exitCode']}", r["stdout"], r["stderr"])


class Runner:
    """Runs a case through the chosen backends; shared by main() and tools/differential/jaic_reduce.py."""

    def __init__(self, jaic, backends, work, wasm_bundle=None, timeout=120, memory_gib=3, cache=None):
        self.jaic, self.backends, self.work = Path(jaic).resolve(), backends, Path(work)
        # `-cache DIR` for the native builds: the library and the functions compiled before are kept in it.
        self.cache = ["-cache", str(Path(cache).resolve())] if cache else []
        self.timeout, self.limit_bytes = timeout, int(memory_gib * 2**30)
        self.wasm = WasmPool(Path(wasm_bundle).resolve(), timeout) if "wasm" in backends else None

    def capped(self, cmd, cwd, jaic=True):
        return sweep.run_limited([str(x) for x in cmd], cwd, self.timeout, self.limit_bytes, jaic=jaic)

    @staticmethod
    def classify(out, err, code):
        if code == -1:
            return Result("timeout" if err == "timeout" else "memory", note=err)
        if code < 0 or code >= 128 and code - 128 in (4, 5, 6, 7, 8, 10, 11):
            return Result("runtime error", out, err, note=f"signal {code}")
        if code != 0 and runtime_error_text(err):
            return Result("runtime error", out, err, note=err.strip().splitlines()[-1][:200] if err.strip() else "")
        return Result(f"exit {code}", out, err)

    def run_interp(self, case):
        out, err, code = self.capped([self.jaic, case.path, "-interp", *(["--", *case.args] if case.args else [])],
                                     case.path.parent)
        err = COMPILE_WARNING.sub("", err)
        if code == 1 and "runtime error" not in err and re.search(r"(^|\n)\S*:\d+:\d+: error(?:\[[a-z0-9-]+\])?:|^error:", err):
            return Result("compile error", note=err.strip()[:300])
        return self.classify(out, err, code)

    def run_native(self, case, backend):
        wasm = backend in WASM_BUILDS
        opt = "O2" if backend == "native-O2" else "O0"
        target = WASM_BUILDS.get(backend, NATIVE_BUILDS.get(backend, []))
        direct = "direct" in target
        name = re.sub(r"[^A-Za-z0-9_.-]", "_", case.id)
        exe = self.work / "bin" / f"{name}-{backend}{'.wasm' if wasm else ''}"
        exe.parent.mkdir(parents=True, exist_ok=True)
        bout, berr, bcode = self.capped([self.jaic, case.path, "-exe", exe, f"-{opt}", *target, *self.cache], case.path.parent)
        berr = COMPILE_WARNING.sub("", berr)
        if bcode != 0:
            if bcode == -1:
                return Result("timeout" if berr == "timeout" else "memory", note=berr)
            if "runtime error" in berr:
                return Result("runtime error", bout, berr, note="during compile-time execution")
            if direct and "direct does not support" in berr:
                return Result("unsupported", note=berr.strip().splitlines()[0][:200])
            if bcode == sweep.NO_MAIN_EXIT:
                return Result("unsupported", note="no main: the program only runs at compile time")
            return Result("compile error", note=berr.strip()[:300])
        if not exe.exists():
            # A metaprogram that takes over the build (its own workspaces, NO_OUTPUT) decides what gets
            # written; the program it compiled is not this executable.
            return Result("unsupported", note="the build wrote no executable at -exe (the program's metaprogram controls output)")
        run = ["node", "--no-warnings", ROOT / "tools/wasi_run.ts", exe] if wasm else [exe]
        if backend in ARM64_BUILDS and platform.machine() not in ("aarch64", "arm64"):
            run = ["qemu-aarch64", "-L", "/usr/aarch64-linux-gnu", exe]
        out, err, code = self.capped([*run, *case.args], case.path.parent, jaic=False)
        exe.unlink(missing_ok=True)
        if wasm and (missing := re.search(r"wasm link error: .*", err)):
            # The program calls a C function Wasi_Runtime does not provide.
            return Result("unsupported", note=missing.group(0)[:200])
        r = self.classify(bout + out, berr + err, code)
        if r.status == "runtime error" and COMPILE_TIME_ONLY in err:
            return Result("unsupported", note=err.strip().splitlines()[-1][:200])
        return r

    @staticmethod
    def normalize(case, r):
        """The wasm engine sees the stdlib at /stdlib and the case directory at /workspace; write host
        paths the same way so paths in messages compare equal."""
        if r.status in ("unsupported", "compile error"):
            return r
        for real, virtual in ((case.root, "/workspace"), (ROOT / "stdlib", "/stdlib")):
            r.stdout = r.stdout.replace(str(real), virtual)
            r.stderr = r.stderr.replace(str(real), virtual)
        return r

    def run(self, case):
        results = {}
        for b in self.backends:
            if b in case.skip:
                results[b] = Result("unsupported", note=case.skip[b])
            elif b == "interp":
                results[b] = self.run_interp(case)
            elif b == "wasm":
                results[b] = Result("unsupported", note="needs program arguments") if case.args else self.wasm.run(case)
            else:
                results[b] = self.run_native(case, b)
            results[b] = self.normalize(case, results[b])
        # A file the sandbox lacks is only an environment difference when a host backend found it.
        if results.get("wasm") and results["wasm"].status == "missing-file":
            host = [r for b, r in results.items() if b != "wasm" and r.status != "unsupported"]
            missing = results["wasm"].note[3:-len(" in the sandbox")]
            if host and all(missing not in r.stderr for r in host):
                results["wasm"] = Result("unsupported", note=results["wasm"].note)
            else:
                results["wasm"].status = "runtime error"
        return case, results


def verdict(case, results):
    """agree, DISAGREE, invalid (every backend fails to compile) or skip (fewer than two ran)."""
    live = {b: r for b, r in results.items() if r.status != "unsupported"}
    if len(live) < 2:
        return "skip"
    if case.must_exit and {r.status for r in live.values()} == {"runtime error"}:
        return "invalid"
    if {r.status for r in live.values()} == {"compile error"}:
        return "invalid"
    with_stderr = all(r.status.startswith("exit") for r in live.values())
    with_output = case.id not in OUTPUT_VARIES
    keys = {r.key(with_stderr, with_output and not (b.startswith("wasm") and case.target_aware))
            for b, r in live.items()}
    if len({k if isinstance(k, str) else k[0] for k in keys}) > 1:
        return "DISAGREE"
    # Full results must agree among the backends compared by output; status-only ones by status.
    return "agree" if len({k for k in keys if not isinstance(k, str)}) <= 1 else "DISAGREE"


def within_budget(run, deadline):
    """`run` limited to cases started before `deadline` (a `time.monotonic()` value, or None for no
    limit): a case reached after it returns None instead of running. Cases already running finish."""
    def limited(case):
        return None if deadline is not None and time.monotonic() >= deadline else run(case)
    return limited


# The program that writes each kind of generated case.
GENERATORS = {"gen": "jaigen.py", "features": "jaigen_features.py"}


def summary_markdown(sets, backends, report, not_started):
    """A short Markdown account of a run (for a CI step summary): what ran, and each case that
    disagreed or failed to compile everywhere, with the command that regenerates it."""
    verdicts = {v: sum(1 for r in report if r["verdict"] == v) for v in ("agree", "DISAGREE", "invalid", "skip")}
    lines = ["### Backend differential run", "",
             f"- sets: {' '.join(f'`{x}`' for x in sets)}; backends: {', '.join(backends)}",
             f"- cases run: {len(report)} ({verdicts['agree']} agree, {verdicts['DISAGREE']} disagree, "
             f"{verdicts['invalid']} fail to compile everywhere, {verdicts['skip']} skipped)"]
    generated = {r["id"]: (GENERATORS[m[1]], int(m[2])) for r in report
                 if (m := re.fullmatch(r"(gen|features)-(\d+)", r["id"]))}
    seeds = [seed for _, seed in generated.values()]
    if seeds:
        lines.append(f"- generated seeds run: {min(seeds)} to {max(seeds)}")
    if not_started:
        lines.append(f"- not started before the time budget ended: {not_started}")
    bad = [r for r in report if r["verdict"] in ("DISAGREE", "invalid")]
    if bad:
        lines += ["", "| case | verdict | results | reproduce |", "| --- | --- | --- | --- |"]
        for r in bad:
            results = ", ".join(f"{b}: {x['status']}" for b, x in r["results"].items())
            tool, seed = generated.get(r["id"], (None, None))
            how = f"`tools/differential/{tool} {seed}`" if tool else f"`{r['path']}`"
            lines.append(f"| {r['id']} | {r['verdict']} | {results} | {how} |")
    else:
        lines += ["", "No divergences."]
    return "\n".join(lines) + "\n"


def add_backend_arguments(ap):
    add_jaic_argument(ap, type=str)
    ap.add_argument("--wasm", help="browser bundle directory (tools/browser/build_scripting_wasm.py --output)")
    ap.add_argument("--backends", default=None,
                    help=f"comma-separated subset of {','.join(ALL_BACKENDS)} (default: all available)")
    ap.add_argument("--timeout", type=float, default=120)
    ap.add_argument("--memory-limit", type=float, default=3, help="GiB per process (default 3)")
    ap.add_argument("--allow-stale", action="store_true",
                    help="run even if the jaic binary is older than the compiler sources")
    ap.add_argument("--cache", metavar="DIR",
                    help="build the native backends with `-cache DIR`, so every program after the first reuses "
                         "the library and the compiled functions kept in it")


def require_wasm64_node():
    """Exits unless `node` can run the wasm64 modules jaic writes. Without this every program
    would count as a divergence."""
    probe = ("process.stdout.write(process.version); "
             f"process.exit(WebAssembly.validate(new Uint8Array({WASM64_PROBE})) ? 0 : 3)")
    need = "the wasm64 backends need node 24 or newer (64-bit memory and tables)"
    try:
        found = subprocess.run(["node", "-e", probe], capture_output=True, text=True, encoding="utf-8", timeout=60)
    except FileNotFoundError:
        sys.exit(f"{need}: `node` is not on PATH, install node 24 (https://nodejs.org)")
    if found.returncode != 0:
        sys.exit(f"{need}: `node` on PATH is {found.stdout or 'broken: ' + found.stderr.strip()}, "
                 "install node 24 (https://nodejs.org)")


def chosen_backends(a):
    backends = a.backends.split(",") if a.backends else [b for b in ALL_BACKENDS
                                                        if (b != "wasm" or a.wasm) and b not in ON_REQUEST]
    for b in backends:
        if b not in ALL_BACKENDS:
            sys.exit(f"unknown backend {b}")
    if any(b in ARM64_BUILDS for b in backends) and platform.machine() not in ("aarch64", "arm64") \
            and not (shutil.which("qemu-aarch64") and shutil.which("aarch64-linux-gnu-gcc")):
        sys.exit("the arm64 backends need `apt-get install qemu-user gcc-aarch64-linux-gnu libc6-dev-arm64-cross`")
    if "wasm" in backends and not a.wasm:
        sys.exit("the wasm backend needs --wasm <bundle dir>")
    if not a.allow_stale and (stale := sweep.stale_sources(Path(a.jaic))):
        sys.exit(f"{a.jaic} is older than {stale}; rebuild it (or pass --allow-stale)")
    if set(backends) & set(WASM64_BUILDS):
        require_wasm64_node()
    return backends


def describe(v, case, results):
    print(f"{v} {case.id}")
    for b, r in results.items():
        print(f"  {b:20} {r.status:14} {r.note[:160]!r}" if r.note else f"  {b:20} {r.status}")
    if v == "DISAGREE":
        print_diff(results)


def work_dir(keep: str | None) -> Path:
    """The absolute directory for programs and build outputs: `keep`, or a new temporary one.

    Backends run from other directories (the sandbox's /workspace), so a relative path would
    name files that are not there.

    >>> work_dir("target/x").is_absolute()
    True
    """
    work = Path(keep).resolve() if keep else Path(tempfile.mkdtemp(prefix="jaic_diff-"))
    work.mkdir(parents=True, exist_ok=True)
    return work


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("sets", nargs="+")
    add_backend_arguments(ap)
    ap.add_argument("--filter", default="")
    ap.add_argument("--jobs", "-j", type=int, default=3)
    ap.add_argument("--keep", help="directory for generated programs and build outputs (default: a temp dir)")
    ap.add_argument("--verbose", "-v", action="store_true")
    ap.add_argument("--json", help="write per-case results here")
    ap.add_argument("--summary", help="write a Markdown summary of the run here (a CI step summary)")
    ap.add_argument("--time-budget", type=float, metavar="SECONDS",
                    help="stop starting new cases after this long; cases already running finish, and the run reports how many it did not start")
    ap.add_argument("--gen-size", type=float, default=1.0, help="tools/differential/jaigen.py --size for gen: sets")
    a = ap.parse_args()

    backends = chosen_backends(a)
    # Some stdlib tests call or link third-party C libraries (rpmalloc, stb_*); the corpus and
    # generated programs need none, so CI does not build them for those.
    if any(not (s == "corpus" or s.startswith(("gen:", "features:"))) for s in a.sets):
        sweep.use_native_libs()
    work = work_dir(a.keep)
    runner = Runner(a.jaic, backends, work, a.wasm, a.timeout, a.memory_limit, a.cache)
    started = time.monotonic()
    todo = [c for s in a.sets for c in cases(s, work / "programs", a.gen_size) if a.filter in c.id]
    deadline = started + a.time_budget if a.time_budget is not None else None
    counts = {"agree": 0, "DISAGREE": 0, "skip": 0, "invalid": 0}
    not_started = 0
    partial = {b: 0 for b in backends}
    report = []
    with ThreadPoolExecutor(max_workers=max(1, a.jobs)) as pool:
        for outcome in pool.map(within_budget(runner.run, deadline), todo):
            if outcome is None:
                not_started += 1
                continue
            case, results = outcome
            v = verdict(case, results)
            counts[v] += 1
            for b, r in results.items():
                if r.status == "unsupported":
                    partial[b] += 1
            report.append({"id": case.id, "path": str(case.path), "verdict": v,
                           "results": {b: vars(r) for b, r in results.items()}})
            if v in ("DISAGREE", "invalid") or a.verbose:
                describe(v, case, results)
            sys.stdout.flush()
    if a.json:
        Path(a.json).write_text(json.dumps(report, indent=1), encoding="utf-8")
    if a.summary:
        Path(a.summary).write_text(summary_markdown(a.sets, backends, report, not_started), encoding="utf-8")
    if not a.keep:
        shutil.rmtree(work, ignore_errors=True)
    skipped = ", ".join(f"{b} {n}" for b, n in partial.items() if n)
    print(f"\n{counts['agree']} agree, {counts['DISAGREE']} disagree, {counts['invalid']} fail to compile everywhere, "
          f"{counts['skip']} skipped (fewer than two backends)" + (f"; unsupported per backend: {skipped}" if skipped else "")
          + (f"; {not_started} not started (time budget)" if not_started else "")
          + f" [{', '.join(backends)}; {time.monotonic() - started:.0f} s]")
    sys.exit(1 if counts["DISAGREE"] or counts["invalid"] else 0)


def print_diff(results):
    """Show the first differing line of stdout/stderr between the first backend and each other one."""
    items = [(b, r) for b, r in results.items() if r.status != "unsupported"]
    base_b, base = items[0]
    for b, r in items[1:]:
        for stream in ("stdout", "stderr"):
            x, y = getattr(base, stream).splitlines(), getattr(r, stream).splitlines()
            if x != y:
                i = next((i for i in range(min(len(x), len(y))) if x[i] != y[i]), min(len(x), len(y)))
                print(f"    {stream} line {i + 1}: {base_b}={x[i] if i < len(x) else '<end>'!r:.120} "
                      f"{b}={y[i] if i < len(y) else '<end>'!r:.120}")


if __name__ == "__main__":
    main()
