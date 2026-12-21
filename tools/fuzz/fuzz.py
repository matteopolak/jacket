#!/usr/bin/env python3
"""The one entry point for the repository's fuzzers (docs/maintainers/tools/fuzzing.md).

    python3 tools/fuzz/fuzz.py list [--kind compiler|stdlib|session] [--json]
    python3 tools/fuzz/fuzz.py run TARGET [--seconds 600] [--workers 1] [--sanitizer address] [-- extra args]
    python3 tools/fuzz/fuzz.py seed [TARGET ...]     # build the starting corpora
    python3 tools/fuzz/fuzz.py replay [--kind ...]   # run the saved crash inputs
    python3 tools/fuzz/fuzz.py cmin TARGET           # minimize a compiler target's corpus
    python3 tools/fuzz/fuzz.py coverage TARGET       # replay a compiler target's corpus with coverage
    python3 tools/fuzz/fuzz.py matrix KIND           # the CI job matrix of one kind, as JSON

Targets come in three kinds. `compiler` targets are cargo-fuzz (libFuzzer) targets of the
`fuzz/` workspace, listed in fuzz/targets.json. `stdlib` targets are the modules under stdlib/ that
fuzz/stdlib/targets.json does not skip; a name is a module path (`Extensions/Json`). `session`
targets are the seeded language-server checkers listed in fuzz/coverage.json. `run` picks the right
tool from the kind, so every target runs the same way.
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
import seed_corpus
import stdlib_fuzz as sf
from toolkit import rust
from toolkit.repo import ROOT

FUZZ = ROOT / "fuzz"
KINDS = ("compiler", "stdlib", "session")


def coverage_manifest() -> dict:
    return json.loads((FUZZ / "coverage.json").read_text(encoding="utf-8"))


def compiler_targets() -> dict:
    return seed_corpus.load_targets()


def stdlib_targets() -> list[str]:
    return sf.fuzzed_modules(sf.load_config())


def kind_of(target: str) -> str:
    if target in compiler_targets():
        return "compiler"
    if target in coverage_manifest()["sessions"]:
        return "session"
    if target in stdlib_targets():
        return "stdlib"
    raise SystemExit(f"unknown target {target}; `fuzz.py list` shows them")


def listing(kind: str | None) -> list[dict]:
    rows = []
    if kind in (None, "compiler"):
        rows += [{"target": t, "kind": "compiler", "timeout": s["timeout"], "max_len": s["max_len"]} for t, s in compiler_targets().items()]
    if kind in (None, "session"):
        rows += [{"target": t, "kind": "session", "covers": s["covers"]} for t, s in coverage_manifest()["sessions"].items()]
    if kind in (None, "stdlib"):
        rows += [{"target": m, "kind": "stdlib"} for m in stdlib_targets()]
    return rows


def host_triple() -> str:
    out = subprocess.run(["rustc", "-vV"], check=True, capture_output=True, text=True, encoding="utf-8").stdout
    return next(line.split(": ", 1)[1] for line in out.splitlines() if line.startswith("host: "))


def memory_mb() -> int:
    meminfo = Path("/proc/meminfo")
    if meminfo.is_file():
        for line in meminfo.read_text(encoding="utf-8").splitlines():
            if line.startswith("MemTotal:"):
                return int(line.split()[1]) // 1024
    return int(subprocess.run(["sysctl", "-n", "hw.memsize"], check=True, capture_output=True, text=True, encoding="utf-8").stdout) // 1048576


def cargo_fuzz(args: list[str]) -> int:
    return subprocess.run(["cargo", "fuzz", *args], cwd=FUZZ, env=rust.nightly_env()).returncode


def fuzz_flags(sanitizer: str) -> list[str]:
    """The flags `cargo fuzz build` and `cargo fuzz run` share, so a build step makes the binary the run uses."""
    return ["--sanitizer", sanitizer, "--debug-assertions", "--target", host_triple()]


def build_command(target: str, sanitizer: str) -> list[str]:
    return ["build", *fuzz_flags(sanitizer), target]


def command_build(args) -> int:
    """Builds a compiler target without running it, so a job can time the build apart from the fuzzing."""
    if kind_of(args.target) != "compiler":
        raise SystemExit(f"{args.target} is not a compiler target")
    return cargo_fuzz(build_command(args.target, args.sanitizer))


def run_compiler(target: str, args) -> int:
    settings = compiler_targets()[target]
    corpus, artifacts = FUZZ / "corpus" / target, FUZZ / "artifacts" / target
    corpus.mkdir(parents=True, exist_ok=True)
    artifacts.mkdir(parents=True, exist_ok=True)
    if not any(corpus.iterdir()):
        seed_corpus.seed([target])
    # Slow targets run a bounded sample of the corpus: fork mode replays all of it before it starts
    # the clock (seed_corpus.trim_corpus).
    seed_corpus.trim_corpus(corpus, settings.get("corpus_max"))
    timeout = settings["timeout"]
    # Each fork-mode worker and the parent get an equal share of the machine's memory, up to 4 GiB.
    # A fixed 4 GiB per worker lets `workers` of them together outgrow a 16 GiB runner, and the kernel
    # then kills one with SIGKILL, which libFuzzer reports as an unexplained "deadly signal".
    rss_limit = min(4096, memory_mb() * 3 // 4 // (args.workers + 1))
    # No sanitizer by default: the compiler is safe Rust except the interpreter's program memory and
    # the native-call glue, which the weekly AddressSanitizer run covers. A program's wild pointer
    # faults on purpose and jaic's own handler reports it, so neither ASan nor libFuzzer may take
    # SIGSEGV. Debug assertions turn arithmetic overflow into panics.
    extra = []
    if args.sanitizer == "address":
        os.environ.setdefault("ASAN_OPTIONS", "detect_leaks=0:handle_segv=0:abort_on_error=1")
        extra.append("-handle_segv=0")
    status = cargo_fuzz([
        "run", *fuzz_flags(args.sanitizer), target, f"corpus/{target}", "--",
        *extra, "-dict=jai.dict", f"-artifact_prefix=artifacts/{target}/", f"-max_total_time={args.seconds}",
        f"-timeout={timeout}", f"-report_slow_units={timeout}", f"-rss_limit_mb={rss_limit}", f"-max_len={settings['max_len']}",
        f"-fork={args.workers}", "-ignore_crashes=1", "-ignore_timeouts=1", "-ignore_ooms=1", "-print_final_stats=1", *args.rest,
    ])
    found = sorted(artifacts.iterdir())
    if found:
        print(f"findings in fuzz/artifacts/{target}:", file=sys.stderr)
        for path in found:
            print(f"  {path.name}", file=sys.stderr)
        return 1
    return status


def run_session(target: str, args) -> int:
    command = coverage_manifest()["sessions"][target]["command"]
    if args.rest:
        command = command[: command.index("--") + 1] + args.rest
    return subprocess.run(command, cwd=ROOT).returncode


def run_stdlib(target: str, args) -> int:
    command = [sys.executable, str(ROOT / "tools/fuzz/stdlib_fuzz.py"), target, "--engine", "--time", str(args.seconds), *args.rest]
    return subprocess.run(command, cwd=ROOT).returncode


def command_run(args) -> int:
    kind = kind_of(args.target)
    return {"compiler": run_compiler, "session": run_session, "stdlib": run_stdlib}[kind](args.target, args)


def command_list(args) -> int:
    rows = listing(args.kind)
    if args.json:
        print(json.dumps(rows, indent=2))
        return 0
    for row in rows:
        detail = row.get("covers") or (f"timeout {row['timeout']}s, input up to {row['max_len']} bytes" if row["kind"] == "compiler" else "")
        print(f"{row['kind']:9} {row['target']:28} {detail}".rstrip())
    return 0


def command_seed(args) -> int:
    seed_corpus.seed(args.targets)
    return 0


def command_replay(args) -> int:
    status = 0
    if args.kind in (None, "compiler"):
        status |= subprocess.run(["cargo", "test", "--locked", "--manifest-path", str(FUZZ / "harness/Cargo.toml")], cwd=ROOT).returncode
    if args.kind in (None, "stdlib"):
        status |= subprocess.run([sys.executable, str(ROOT / "tools/fuzz/stdlib_fuzz.py"), "--replay", *args.rest], cwd=ROOT).returncode
    return 1 if status else 0


def command_cmin(args) -> int:
    settings = compiler_targets()[args.target]
    return cargo_fuzz([
        "cmin", "--sanitizer", "none", "--debug-assertions", "--target", host_triple(), args.target, f"corpus/{args.target}", "--",
        f"-timeout={settings['timeout']}", "-rss_limit_mb=4096",
    ])


def command_coverage(args) -> int:
    settings = compiler_targets()[args.target]
    seed_corpus.trim_corpus(FUZZ / "corpus" / args.target, settings.get("corpus_max"))
    return cargo_fuzz([
        "coverage", "--sanitizer", "none", "--target", host_triple(), args.target, f"corpus/{args.target}", "--",
        f"-timeout={settings['timeout']}", "-rss_limit_mb=4096",
    ])


def command_matrix(args) -> int:
    if args.kind == "compiler":
        print(json.dumps({"target": list(compiler_targets())}, separators=(",", ":")))
    elif args.kind == "stdlib":
        print(json.dumps(sf.matrix(sf.load_config()), separators=(",", ":")))
    else:
        print(json.dumps({"target": list(coverage_manifest()["sessions"])}, separators=(",", ":")))
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="command", required=True)
    p = sub.add_parser("list", help="every target with its kind")
    p.add_argument("--kind", choices=KINDS)
    p.add_argument("--json", action="store_true")
    p.set_defaults(run=command_list)
    p = sub.add_parser("run", help="fuzz one target")
    p.add_argument("target")
    p.add_argument("--seconds", type=int, default=600, help="libFuzzer time, per target (stdlib: per module)")
    p.add_argument("--workers", type=int, default=1, help="fork-mode workers (compiler targets)")
    p.add_argument("--sanitizer", choices=("none", "address"), default=os.environ.get("FUZZ_SANITIZER", "none"))
    p.set_defaults(run=command_run)
    p = sub.add_parser("build", help="build one compiler target for `run`, without running it")
    p.add_argument("target")
    p.add_argument("--sanitizer", choices=("none", "address"), default=os.environ.get("FUZZ_SANITIZER", "none"))
    p.set_defaults(run=command_build)
    p = sub.add_parser("seed", help="build the starting corpora of compiler targets")
    p.add_argument("targets", nargs="*")
    p.set_defaults(run=command_seed)
    p = sub.add_parser("replay", help="run the saved crash inputs")
    p.add_argument("--kind", choices=("compiler", "stdlib"))
    p.set_defaults(run=command_replay)
    for name, function in (("cmin", command_cmin), ("coverage", command_coverage)):
        p = sub.add_parser(name)
        p.add_argument("target")
        p.set_defaults(run=function)
    p = sub.add_parser("matrix", help="the CI job matrix of one kind")
    p.add_argument("kind", choices=KINDS)
    p.set_defaults(run=command_matrix)
    args, rest = parser.parse_known_args()
    args.rest = [a for a in rest if a != "--"]
    if args.command not in ("run", "replay") and args.rest:
        parser.error(f"unexpected arguments: {' '.join(args.rest)}")
    if shutil.which("cargo") is None and args.command in ("run", "build", "cmin", "coverage"):
        raise SystemExit("cargo is not installed")
    return args.run(args)


if __name__ == "__main__":
    sys.exit(main())
