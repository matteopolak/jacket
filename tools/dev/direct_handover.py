#!/usr/bin/env python3
"""Run, on a real Mac or Windows machine, the `-backend direct` checks a Linux host cannot run.

    python3 tools/dev/direct_handover.py              # everything this host can run
    python3 tools/dev/direct_handover.py --keep DIR   # keep the built corpus programs in DIR
    python3 tools/dev/direct_handover.py --llvm dynamic   # jaic's default features

On macOS it runs `macho_links` (a Mach-O object of ours linked by the system linker and run); on
Windows `coff_links` (the same for COFF, an ignored test elsewhere). Then it builds every corpus
program with a runtime expectation with `-backend direct`, runs it, and compares the exit code and
output with the corpus manifest: on a Mac for arm64 (`aarch64-apple-darwin`, on Apple silicon) and
x86-64 (`x86_64-apple-darwin`, under Rosetta 2 there: `softwareupdate --install-rosetta`), on
Windows for x86-64 (emulated on arm64). Programs the interpreter does not pass are left out, as
`corpus_runs_natively_with` does.

jaic is built with the features CI builds it with on that OS (`--llvm ci`, the default): on Windows
`--no-default-features --features static-llvm` for the host's MSVC target, with
`-C target-feature=+crt-static` in `CARGO_TARGET_<TRIPLE>_RUSTFLAGS`, since the official LLVM release
is built against the static C runtime (.github/actions/setup-windows); on macOS the default
features. `--llvm dynamic` or `--llvm static` choose instead.

It prints one line per step and a pass/fail summary, and exits 1 when anything failed. It needs
cargo, and the system toolchain jaic links with (Xcode's command line tools; Visual Studio's C++
tools with the Windows SDK). See docs/maintainers/native/direct-backend.md.
"""
import argparse
import json
import os
import platform
import shutil
import subprocess
import sys
import tempfile
import time
from dataclasses import dataclass
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT

# `jaic-cli`'s features for each `--llvm` choice.
LLVM_FEATURES = {
    "dynamic": [],
    "static": ["--no-default-features", "--features", "static-llvm"],
}
CRT_STATIC = "-C target-feature=+crt-static"


@dataclass
class Case:
    id: str
    source: Path
    exit_code: int
    stdout: str
    error: str | None


@dataclass
class Step:
    name: str
    ok: bool
    detail: str = ""


def corpus_cases(root: Path = ROOT) -> list[Case]:
    """The corpus cases with a runtime expectation, from tests/corpus/manifest.json."""
    corpus = root / "tests" / "corpus"
    manifest = json.loads((corpus / "manifest.json").read_text(encoding="utf-8"))
    cases = []

    for case in manifest["cases"]:
        runtime = case.get("runtime")

        if runtime is None:
            continue

        cases.append(
            Case(
                id=case["id"],
                source=corpus / case["source"],
                exit_code=runtime.get("exit_code", 0),
                stdout=runtime.get("stdout", ""),
                error=runtime.get("error"),
            )
        )

    return cases


def matches(case: Case, code: int, stdout: str, stderr: str) -> bool:
    """Whether a run is what `case` expects (`corpus_runs_natively_with`'s rule)."""
    if case.error is not None:
        status = code != 0 and case.error in stderr
    else:
        status = code == case.exit_code

    return status and stdout.replace("\r\n", "\n") == case.stdout


def run(command: list, cwd: Path | None = None) -> subprocess.CompletedProcess:
    return subprocess.run(
        [str(c) for c in command],
        cwd=cwd,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )


def cargo_test(name: str, package: str, target: str, filter_: str, ignored: bool) -> Step:
    """One Rust test by name, through nextest when it is installed."""
    if shutil.which("cargo-nextest"):
        command = ["cargo", "nextest", "run", "-p", package, "--test", target, filter_]

        if ignored:
            command += ["--run-ignored", "all"]
    else:
        command = ["cargo", "test", "-p", package, "--test", target, filter_, "--"]

        if ignored:
            command.append("--include-ignored")

    done = run(command, cwd=ROOT)
    tail = "\n".join((done.stdout + done.stderr).strip().splitlines()[-15:])

    return Step(name, done.returncode == 0, "" if done.returncode == 0 else tail)


def built_executable(messages: str) -> Path | None:
    """The executable a `cargo build --message-format=json` built, from its messages."""
    found = None

    for line in messages.splitlines():
        try:
            message = json.loads(line)
        except json.JSONDecodeError:
            continue

        if message.get("reason") == "compiler-artifact" and message.get("executable"):
            found = Path(message["executable"])

    return found


def corpus_triples(system: str, arm64: bool) -> list[str]:
    """The targets whose corpus programs this host runs: a Mac's own CPU and, on Apple silicon,
    x86-64 under Rosetta 2; Windows' x86-64 (emulated on arm64)."""
    if system == "Darwin":
        return ["aarch64-apple-darwin", "x86_64-apple-darwin"] if arm64 else ["x86_64-apple-darwin"]

    if system == "Windows":
        return ["x86_64-pc-windows-msvc"]

    return []


def host_triple(system: str, arm64: bool) -> str:
    cpu = "aarch64" if arm64 else "x86_64"

    return f"{cpu}-apple-darwin" if system == "Darwin" else f"{cpu}-pc-windows-msvc"


def ci_llvm(system: str) -> str:
    """How CI builds jaic on `system`: the static LLVM release on Windows, the dynamic one elsewhere."""
    return "static" if system == "Windows" else "dynamic"


def build_command(system: str, arm64: bool, llvm: str, environ: dict) -> tuple[list[str], dict]:
    """The `cargo build` of jaic and its environment. On Windows, as CI does, a static LLVM is
    built for the host's MSVC target with the static C runtime: the flag goes in the target's
    own RUSTFLAGS (`--target` keeps it off build scripts), or in RUSTFLAGS when that is set,
    since it overrides the target's."""
    command = ["cargo", "build", "-p", "jaic-cli", "--bin", "jaic", "--message-format=json"]
    command += LLVM_FEATURES[llvm]
    env = dict(environ)

    if system == "Windows" and llvm == "static":
        triple = host_triple(system, arm64)
        name = (
            "RUSTFLAGS"
            if env.get("RUSTFLAGS")
            else "CARGO_TARGET_" + triple.upper().replace("-", "_") + "_RUSTFLAGS"
        )

        if CRT_STATIC not in env.get(name, ""):
            env[name] = f"{env.get(name, '')} {CRT_STATIC}".strip()

        command += ["--target", triple]

    return command, env


def build_jaic(command: list[str], env: dict) -> Path:
    done = subprocess.run(command, cwd=ROOT, env=env, capture_output=True, text=True, encoding="utf-8", errors="replace")
    jaic = built_executable(done.stdout)

    if done.returncode != 0 or jaic is None:
        sys.exit(f"{' '.join(command)} failed:\n{done.stderr}")

    return jaic


def corpus_with_direct(jaic: Path, triple: str, out: Path) -> list[Step]:
    """Every corpus case the interpreter passes, built with `-backend direct` for `triple` and run."""
    steps = []
    exe = ".exe" if "windows" in triple else ""

    for case in corpus_cases():
        interp = run([jaic, "-interp", case.source], cwd=case.source.parent)

        if not matches(case, interp.returncode, interp.stdout, interp.stderr):
            continue

        program = out / f"{case.id}{exe}"
        build = run(
            [jaic, "-backend", "direct", "-target", triple, case.source, "-exe", program],
            cwd=case.source.parent,
        )
        name = f"corpus {triple} {case.id}"

        if build.returncode != 0:
            steps.append(Step(name, False, f"build: {build.stderr.strip()}"))
            continue

        try:
            ran = run([program], cwd=case.source.parent)
        except OSError as e:
            hint = " (install Rosetta 2: softwareupdate --install-rosetta)" if "apple" in triple else ""
            steps.append(Step(name, False, f"run: {e}{hint}"))
            continue

        if matches(case, ran.returncode, ran.stdout, ran.stderr):
            steps.append(Step(name, True))
        else:
            steps.append(
                Step(
                    name,
                    False,
                    f"exit {ran.returncode}, stdout {ran.stdout!r} "
                    f"(expected exit {case.exit_code}, stdout {case.stdout!r})",
                )
            )

    if not steps:
        steps.append(Step(f"corpus {triple}", False, "no corpus case passes under the interpreter"))

    return steps


# Waits between attempts to remove the programs' folder: about 30 seconds in all.
REMOVE_DELAYS = (0.1, 0.2, 0.5, 1.0, 2.0, 4.0, 8.0, 15.0)


def remove_tree(path: Path, rmtree=shutil.rmtree, sleep=time.sleep, delays=REMOVE_DELAYS) -> list[str]:
    """Removes the folder of built programs, and says how that went.

    On Windows a program's file can stay open for a moment after the program has exited and
    been waited for: Windows on arm64 runs x86-64 programs through its emulator, whose cache
    service reads the executable after the run, and an antivirus scan does the same. Deleting it
    then fails with `WinError 5`. That handle is not ours (the runs are `subprocess.run` calls,
    finished and with their pipes closed), so the removal is retried with a bounded backoff, and
    every retry is reported. Only when the folder still cannot be removed is it left in place,
    with a warning naming it; the checks' results do not change.
    """
    notes = []

    for attempt, delay in enumerate((*delays, None)):
        try:
            rmtree(path)
        except FileNotFoundError:
            pass
        except OSError as e:
            if delay is None:
                notes.append(
                    f"WARNING: left {path} in place: still in use after {attempt} retries "
                    f"({e}); delete it yourself"
                )
                return notes

            notes.append(f"NOTE: {e}; retrying the removal in {delay:g} s")
            sleep(delay)
            continue

        if attempt:
            notes.append(
                f"NOTE: removed {path} after {attempt} retries: a program's file stayed open after "
                "it exited (the x86-64 emulator's cache or an antivirus scan, not this script)"
            )

        return notes

    return notes


def summary(steps: list[Step]) -> tuple[str, bool]:
    """The report: a line per step, then the totals."""
    lines = []

    for step in steps:
        lines.append(f"{'PASS' if step.ok else 'FAIL'}  {step.name}")

        if not step.ok and step.detail:
            lines.extend(f"      {line}" for line in step.detail.splitlines())

    failed = sum(not s.ok for s in steps)

    lines.append(f"{len(steps) - failed} passed, {failed} failed")
    return "\n".join(lines), failed == 0


def is_arm64(system: str) -> bool:
    """Whether the machine is arm64, also when this Python runs under Rosetta 2 or emulation."""
    if system == "Darwin":
        done = run(["sysctl", "-n", "hw.optional.arm64"])

        return done.returncode == 0 and done.stdout.strip() == "1"

    machine = os.environ.get("PROCESSOR_ARCHITEW6432") or platform.machine()

    return machine.upper() in ("ARM64", "AARCH64")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--keep", type=Path, help="keep the built corpus programs in this folder")
    parser.add_argument(
        "--llvm",
        choices=["ci", *LLVM_FEATURES],
        default="ci",
        help="the LLVM jaic links: as CI builds it on this OS (default; static on Windows), "
        "dynamic (jaic's default features) or static",
    )
    args = parser.parse_args()
    system = platform.system()

    if system not in ("Darwin", "Windows"):
        print(f"this runs on macOS or Windows; this host is {system}", file=sys.stderr)
        return 2

    arm64 = is_arm64(system)
    llvm = ci_llvm(system) if args.llvm == "ci" else args.llvm
    # The checkout's modules, for a jaic run from the target folder.
    os.environ.setdefault("JAIC_STDLIB", str(ROOT / "stdlib"))
    steps = []

    if system == "Darwin":
        steps.append(cargo_test("macho_links", "jaic-object", "macho_link", "macho_links", False))
    else:
        steps.append(cargo_test("coff_links", "jaic-object", "coff_cc", "coff_links", True))

    jaic = build_jaic(*build_command(system, arm64, llvm, dict(os.environ)))

    for triple in corpus_triples(system, arm64):
        if args.keep:
            out = args.keep / triple
            out.mkdir(parents=True, exist_ok=True)
            steps += corpus_with_direct(jaic, triple, out)
        else:
            out = Path(tempfile.mkdtemp(prefix="direct-handover-"))

            try:
                steps += corpus_with_direct(jaic, triple, out)
            finally:
                for note in remove_tree(out):
                    print(note, file=sys.stderr, flush=True)

    text, ok = summary(steps)

    print(text)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
