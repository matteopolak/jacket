#!/usr/bin/env python3
"""The one entry point for the repository's fuzzers (tools/fuzz/fuzz.py).

    python3 tools/fuzz/fuzz.py list [--kind compiler|stdlib|session] [--json]
    python3 tools/fuzz/fuzz.py run TARGET [--seconds 600] [--workers 1] [--sanitizer none|address] [-- extra args]
    python3 tools/fuzz/fuzz.py build TARGET [--sanitizer none|address]   # build a compiler target without running it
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

Every panic, abort, hang, stack overflow and runaway allocation is a bug: bad input must give a diagnostic. `jaifmt` must also not change what a program means. All fuzzers are listed and run by one command:

```sh
python3 tools/fuzz/fuzz.py list                       # every target and its kind
python3 tools/fuzz/fuzz.py run check --seconds 1200 --workers 4
python3 tools/fuzz/fuzz.py build check --sanitizer address     # only build it, as the weekly job does before it fuzzes
python3 tools/fuzz/fuzz.py run Extensions/Json --seconds 300      # a stdlib module
python3 tools/fuzz/fuzz.py run typing_session                      # a seeded language-server session
python3 tools/fuzz/fuzz.py replay                     # every saved crash input
```
`run` takes `--seconds` (default 600), `--workers` (compiler targets, default 1) and `--sanitizer` (`none` by default, or the `FUZZ_SANITIZER` environment variable); arguments after `--` go to the underlying tool. `seed`, `cmin`, `coverage` and `matrix` serve CI; `python3 tools/fuzz/fuzz.py --help` lists them. `cargo install cargo-fuzz` first.

## Where things live

| Path | Holds |
| --- | --- |
| `tools/fuzz/fuzz.py` | the runner above |
| `tools/fuzz/` | the other fuzz Python: `seed_corpus.py` (starting corpora), `stdlib_fuzz.py` (stdlib driver), `crash_summary.py`, `coverage_summary.py`, `validate_crash_summary.py`, `check_targets.py`, `sync_targets.py`, and their tests |
| `fuzz/targets.json` | the compiler targets: input size, timeout, seed tree |
| `fuzz/coverage.json` | the coverage list: for each crate its targets, or why it has none; and the seeded session targets |
| `fuzz/stdlib/` | `targets.json` (stdlib modules and procedures left out, with reasons), `discover.jai`, `properties/<Module>.jai` |
| `fuzz/harness`, `fuzz/fuzz_targets` | one function per compiler target taking `&[u8]`, and its libFuzzer entry |
| `fuzz/regressions/<target>/`, `fuzz/regressions/stdlib/` | minimized inputs of fixed crashes, replayed on every push |
| `fuzz/seeds*`, `fuzz/jai.dict` | hand-written seed programs and the libFuzzer dictionary |
| `fuzz/corpus/<target>/`, `fuzz/artifacts/<target>/`, `fuzz/coverage/<target>/` | generated, not committed |
| `crates/jai-language-server/examples/{typing,workspace}_fuzz.rs` | the seeded session checkers |

Names: a compiler target is a snake_case name that is its harness function, its `fuzz_targets/<name>.rs` file and its `regressions/<name>/` folder. A stdlib target is the module path (`Extensions/Json`). A session target is `<what>_session`.

## Kinds of target

- **compiler**: cargo-fuzz (libFuzzer) targets of the `fuzz/` workspace, which has its own lockfile (after a dependency change of a shared crate, update both). Details below.
- **stdlib**: a type-driven fuzzer for every stdlib module, `tools/fuzz/stdlib_fuzz.py`.
- **session**: the seeded checkers of the language server (`typing_session`, `workspace_session`). Their libFuzzer counterparts are the `lsp_typing` and `lsp_workspace` targets.

## The coverage list

`fuzz/coverage.json` is the one list of what is fuzzed. Every crate under `crates/` has an entry that names its targets (`targets`, or `stdlib` for the stdlib driver) or says why it has none (`exempt`, with the reason). Every compiler and session target must appear in some entry. `python3 tools/fuzz/check_targets.py` runs in CI and fails on a crate with no entry, an empty reason, an unknown target name, and a target no entry lists. The same rule holds inside the stdlib: a module is fuzzed unless `fuzz/stdlib/targets.json` skips it with a reason. New fuzz coverage means a new line in these files, not a new script.

## Compiler targets

`fuzz/harness` has no libFuzzer dependency, so `cargo test` replays `fuzz/regressions/` through it without a sanitizer build. `lsp_json` also checks that the framing layer gives the same messages however its input is cut into pieces (the first two input bytes choose the piece size and body limit), and hands the session the messages the decoder gives, from the framed lines and from the raw bytes read as a stream. `program_memory` runs the interpreter's program-memory accessor (unsafe code) through random loads, stores, copies, fills and atomics over a buffer and compares each with the same operation on a slice. These targets read what jacket and the interpreter take from outside:

| Target | Reads | Checks |
| --- | --- | --- |
| `jacket_dep` | gitlinks, `.gitmodules`, `git ls-remote` output, a dependency spec and a dependency's `jacket.toml`, separated by `0xff` bytes | every submodule path and every search folder a dependency adds stays inside the project or the dependency |
| `windows_imports` | a Windows import library (the first byte picks the CPU) | each DLL it names is a bare file name, and each import names one of them |
| `doc_diagnostic` | a compiler message, coloured for the docs site | the output is balanced `<span>` markup whose text is the escaped input |
| `coverage` | a `jaic -coverage` run file and `llvm-dwarfdump` line table, separated by a `0xff` byte | a test's rows are inside its block table, and each block's lines are valid |
| `codeview` | a Jai type name, as the native backend writes it into CodeView debug info | without `<` or `>` in the input, every `<` the name gains is closed, and none closes early |
| `direct_alloc` | a random function chosen by the input (the first byte picks registers per class and how the target lowers) | the `direct` backend's register allocator gives every operand the IR value it names, a value read in another block comes from a home stored in its own block, and no destroyed register is read |
| `asm_labels` | a function the input writes, in x86-64 or arm64: branches of every form to labels, filler and binds | resolving fails only for a label never bound or a branch out of reach, and otherwise every branch field decodes to its label's position with no other bit changed |
| `object_write` | the sink calls of a code generator, for an ELF, Mach-O, COFF or wasm object: functions, data, external symbols, relocations of any kind | the writer returns an error or a file that parses, with no scratch file left, the appended bytes in place and every global symbol defined |
| `deb` | a Debian package (`ar` archive) | a found `data.tar*` member lies inside the input, after the archive header |
| `dap` | a Debug Adapter Protocol client stream (framed JSON requests) | the server answers or refuses every message and ends the session without panicking |


- The runner gives each worker and the parent an equal share of three quarters of the machine's memory as libFuzzer's `-rss_limit_mb`, up to 4 GiB, so the workers together stay under the machine's memory and an over-limit input is reported as an out-of-memory finding instead of a kernel kill ("deadly signal").
- Replay one saved crash: `cargo run --release --manifest-path fuzz/harness/Cargo.toml --example replay -- check fuzz/artifacts/check/crash-*`.
- Compile-time code and `main` run in the playground sandbox. `STEP_BUDGET` (`fuzz/harness/src/lib.rs`) stops loops. The interpreter uses real memory, so an input building a pointer from an integer can crash the fuzzer without a compiler bug.
- Corpora are built by `fuzz.py seed` and not committed. A target whose input is not source text (`"seeds": "raw"` in `targets.json`) starts from the files in `fuzz/seeds_raw/<target>/`, which `cargo test` also runs (`harness/tests/raw_seeds.rs`). An entry with `not_nightly` (the reason) is left out of the nightly job and runs by name.
- Every fixed crash gets its minimized input in `fuzz/regressions/<target>/` and a test next to the fix.
- Span-reading code must use `SourceMap::snippet`/`try_get`; declaration spans can be `Span::NONE`.

To add a target: `pub fn <name>(data: &[u8])` in `harness/src/lib.rs`, a file in `fuzz_targets/`, an entry in `targets.json` and in an area of `coverage.json`, then `python3 tools/fuzz/sync_targets.py`. For the generator, add statement kinds in `stmt`, expressions in `expr`, declarations in `top_decl`; never generate pointers made from integers.

## CI

| Workflow | Runs |
| --- | --- |
| `ci.yml`, `fuzz-regressions` | `fuzz.py replay --kind compiler`: the saved inputs, on every push and pull request |
| `ci.yml`, `stdlib-runtime` | `fuzz.py replay --kind stdlib`: the stored stdlib cases |
| `ci.yml`, step "Fuzz targets and coverage list" | `check_targets.py`: the coverage list and the stdlib opt-outs |
| `fuzz.yml` | nightly: one job per compiler target and per group of ten stdlib modules, from `fuzz.py matrix`; Sundays also minimize each corpus (`fuzz.py cmin`) |
| `fuzz-weekly.yml` | `interp`, `check`, `metaprogram` and `generated` under AddressSanitizer (`--sanitizer address`), `interp` and `check` in six jobs that each take a share of the corpus (`--shard K/6`), and a coverage table of each compiler target's corpus (`fuzz.py coverage`, summarized by `coverage_summary.py`; the full per-file report is an artifact) |

CI keeps each nightly corpus as a two-week artifact of `fuzz.yml` (`.github/actions/fuzz-corpus` restores the newest), not as a cache entry, so the corpora never use up the cache budget. The matrices come from the manifests, so a new target or stdlib module is fuzzed nightly with no workflow edit.

## Crash summaries

On a fuzz failure, `tools/fuzz/crash_summary.py` appends each retained input's identity, SHA-256, a bounded hex/text view and the replay panic and backtrace to the Actions summary. A replay build failure is a reporting failure: the inputs stay visible, no replay is attempted and the command exits 1. The summary step is `continue-on-error`, so its result stays separate from the failed fuzz step's.

`tools/fuzz/validate_crash_summary.py` compiles a small Rust harness that panics on known bytes and checks panic capture, the non-zero replay status, the bounded backtrace, the exact input bytes and the report. It is synthetic and finds no compiler bug.

```sh
python3 tools/fuzz/validate_crash_summary.py --out target/panic-summary
# Hosted, manual only (the `fuzz-summary-acceptance` job of ci.yml):
gh workflow run ci.yml --ref YOUR_BRANCH -F fuzz_summary=true
```
`summary.md`, `replay.json` and the hash-named input are the output; the hosted job uploads them even when the validator fails. `--phase fuzz` builds the harness and runs the deliberate panic (it exits non-zero); `--phase summary` reports on what an earlier `--phase fuzz` left in `--out`; the default `all` does both.

Change the report format in `crash_summary.py`, real-process acceptance in `validate_crash_summary.py` and boundary tests in `test_crash_summary.py`.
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
    if args.shard:
        seed_corpus.shard_corpus(corpus, args.shard)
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


def shard_of(text: str) -> tuple[int, int]:
    """`K/N` as (K, N), with 1 <= K <= N."""
    index, _, count = text.partition("/")
    if not (index.isdigit() and count.isdigit() and 1 <= int(index) <= int(count)):
        raise argparse.ArgumentTypeError(f"`{text}` is not a shard such as 2/6")
    return int(index), int(count)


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


# Seconds one input may take in the coverage replay. The build that counts coverage is slower than the one that
# fuzzes, and the replay stops at the first timeout, so an input near a target's own limit would end the report.
COVERAGE_TIMEOUT = 30


def command_coverage(args) -> int:
    settings = compiler_targets()[args.target]
    seed_corpus.trim_corpus(FUZZ / "corpus" / args.target, settings.get("corpus_max"))
    return cargo_fuzz([
        "coverage", "--sanitizer", "none", "--target", host_triple(), args.target, f"corpus/{args.target}", "--",
        f"-timeout={max(settings['timeout'], COVERAGE_TIMEOUT)}", "-rss_limit_mb=4096",
    ])


def command_matrix(args) -> int:
    if args.kind == "compiler":
        # An entry with `not_nightly` says why the nightly job leaves it out; `run` still takes it.
        nightly = [target for target, entry in compiler_targets().items() if "not_nightly" not in entry]
        print(json.dumps({"target": nightly}, separators=(",", ":")))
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
    p.add_argument("--shard", type=shard_of, help="K/N: keep only this share of the corpus (compiler targets)")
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
