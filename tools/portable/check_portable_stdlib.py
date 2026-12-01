#!/usr/bin/env python3
"""Build the portable stdlib's native fixtures and run its integration checks.

The module tests themselves (including every expected runtime fault and compile-time
rejection) run under `jacket test`; this driver builds the fixtures they read from
target/portable-tests, then runs what a test cannot: the generated-data cross-checks,
parent-exit cancellation, the fatal-signal crash handlers and the float power audit.
`--check-target OS/CPU` type-checks, for that target, the compiler regressions
(`stdlib_runtime.py --modes check`) and the modules' golden tests that apply to it
(`jacket_tests.cross_check`).
"""

import argparse
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import time
from portable_toolchain import checked_compiler
from stdlib.jacket_tests import cross_check
from toolkit.cli import add_jaic_argument
from toolkit.repo import ROOT
from repo_output import output_dir


# Fatal-signal programs: the process must die by the signal after printing both texts.
CRASH_FAULTS = {
    "stdlib/Runtime_Support_Crash_Handler/tests/driven/faults/basics.jai": (
        "crash signal 11",
        "native stack:",
    ),
    "stdlib/Runtime_Support_Crash_Handler/tests/driven/faults/memory-fault.jai": (
        "crash signal ",
        "native stack:",
    ),
    "stdlib/Runtime_Support_Crash_Handler/tests/driven/faults/stack-overflow.jai": (
        "stack overflow",
        "native stack:",
    ),
    "stdlib/Runtime_Support_Crash_Handler/tests/driven/faults/stack-overflow-thread.jai": (
        "stack overflow",
        "native stack:",
    ),
}

# The interpreter bounds its own call depth and stack, so a runaway recursion under `-interp`
# ends in its checked runtime error (exit 1, no native stack) before the guard page is reached.
# Only the native executable gets the crash handler's report and dies by the signal.
INTERPRETER_CHECKED_FAULTS = {
    "stdlib/Runtime_Support_Crash_Handler/tests/driven/faults/stack-overflow.jai",
    "stdlib/Runtime_Support_Crash_Handler/tests/driven/faults/stack-overflow-thread.jai",
}


def run(command, env, expected=None, cwd=ROOT, expected_stderr="", expected_code=0):
    result = subprocess.run(
        command, cwd=cwd, env=env, text=True, capture_output=True, timeout=45
    )
    matches = (
        expected(result.stdout)
        if callable(expected)
        else expected is None or result.stdout == expected
    )
    if result.returncode != expected_code or not matches:
        print("FAILED:", " ".join(map(str, command)), file=sys.stderr)
        print(result.stdout, end="", file=sys.stderr)
        print(result.stderr, end="", file=sys.stderr)
        raise RuntimeError(f"exit={result.returncode}, expected stdout={expected!r}")
    if result.stderr != expected_stderr:
        print(result.stderr, end="", file=sys.stderr)
        raise RuntimeError("unexpected compiler/runtime diagnostics")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    add_jaic_argument(parser)
    parser.add_argument("--jacket", type=Path, help="the jacket for --check-target (default: the one beside --jaic)")
    parser.add_argument(
        "--stdlib", type=Path, help="Production tree; no source overlays"
    )
    parser.add_argument(
        "--posix-root",
        type=Path,
        help="new independently implemented POSIX module directory",
    )
    parser.add_argument("--native", action="store_true")
    parser.add_argument(
        "--keep-going",
        action="store_true",
        help="Run independent cases after failures; overall exit still fails",
    )
    parser.add_argument(
        "--hash-root",
        type=Path,
        help="new independently implemented Hash module directory for allocator integration",
    )
    parser.add_argument(
        "--curl-root",
        type=Path,
        help="new Curl module directory; defaults beside the supplied POSIX module",
    )
    parser.add_argument(
        "--check-target",
        action="append",
        default=[],
        help="OS/CPU pair, e.g. linux/x64; type-checks the catalogue for that target",
    )
    args = parser.parse_args()
    compiler = checked_compiler(args.jaic, parser)
    subprocess.run(
        [sys.executable, "-B", str(ROOT / "tools/portable/build_portable.py"), "zip"],
        cwd=ROOT,
        check=True,
    )
    subprocess.run(
        [
            sys.executable,
            "-B",
            str(ROOT / "tools/portable/build_portable.py"),
            "archive",
        ],
        cwd=ROOT,
        check=True,
    )
    subprocess.run(
        [
            sys.executable,
            "-B",
            str(ROOT / "tools/portable/check_portable_mpeg_matrix.py"),
        ],
        cwd=ROOT,
        check=True,
    )
    if args.stdlib:
        root = args.stdlib.resolve(strict=True)
    else:
        if not args.posix_root:
            parser.error(
                "supply --stdlib for production or --posix-root for explicit staging"
            )
        root = output_dir("portable-integration-stdlib")
        shutil.copytree(ROOT / "stdlib", root, dirs_exist_ok=True)
        shutil.copytree(args.posix_root, root / "POSIX", dirs_exist_ok=True)
        if args.hash_root:
            shutil.copytree(args.hash_root, root / "Hash", dirs_exist_ok=True)
            shutil.copytree(
                args.hash_root.parent / "internal/hash",
                root / "internal/hash",
                dirs_exist_ok=True,
            )
        curl_root = args.curl_root or args.posix_root.parent / "Curl"
        if not curl_root.is_dir():
            parser.error("supply the new Curl dependency with --curl-root")
        shutil.copytree(curl_root, root / "Curl", dirs_exist_ok=True)
        shutil.copytree(
            curl_root.parent / "internal/bindings",
            root / "internal/bindings",
            dirs_exist_ok=True,
        )
    subprocess.run(
        [sys.executable, "-B", str(ROOT / "tools/portable/build_portable.py"), "mpeg"],
        cwd=ROOT,
        check=True,
    )
    subprocess.run(
        [sys.executable, "-B", str(ROOT / "tools/portable/build_portable.py"), "meow"],
        cwd=ROOT,
        check=True,
    )
    env = dict(os.environ, JAIC_STDLIB=str(root))
    output = output_dir("portable-tests")
    output.mkdir(parents=True, exist_ok=True)
    if args.native:
        subprocess.run(
            [
                sys.executable,
                "-B",
                str(ROOT / "tools/portable/check_portable_runtime_configuration.py"),
                "--jaic",
                str(compiler),
                "--stdlib",
                str(root),
            ],
            cwd=ROOT,
            env=env,
            check=True,
        )
        if sys.platform == "darwin":
            subprocess.run(
                [
                    sys.executable,
                    "-B",
                    str(ROOT / "tools/portable/check_portable_watcher.py"),
                    "--jaic",
                    str(compiler),
                    "--stdlib",
                    str(root),
                ],
                cwd=ROOT,
                env=env,
                check=True,
            )
    run(
        [str(compiler), "-check", str(ROOT / "stdlib/prelude/tests/bootstrap.jai")], env
    )
    failures = []
    # This fixture emits 2300 numerical rows, not the ordinary "ok" protocol.
    # Its independent rational cross-check remains mandatory, including interpreter execution.
    sweep = [
        sys.executable,
        str(ROOT / "tools/stdlib/check_float_power_sweep.py"),
        "--jaic",
        str(compiler),
        "--stdlib",
        str(root),
    ]
    sweep += ["--interp", "--wasm"] if args.native else ["--interp-only"]
    try:
        subprocess.run(sweep, cwd=ROOT, env=env, check=True)
    except (subprocess.CalledProcessError, OSError) as error:
        if not args.keep_going:
            raise
        failures.append("float-power-sweep exact-rational audit")
        print("FAILED specialized float-power audit:", error, flush=True)
    parent_source = ROOT / "stdlib/Process/tests/parent.jai"
    for native in [False, True] if args.native else [False]:
        for keep in [False, True]:
            marker = parent_source.parent / (
                "process-retained-marker.tmp" if keep else "process-killed-marker.tmp"
            )
            marker.unlink(missing_ok=True)
            extra = ["-add", "PROCESS_KEEP_ALIVE :: true;"] if keep else []
            try:
                if native:
                    executable = output / f"parent-{keep}"
                    run(
                        [
                            str(compiler),
                            str(parent_source),
                            *extra,
                            "-exe",
                            str(executable),
                        ],
                        env,
                    )
                    run([str(executable)], env, "ok\n", parent_source.parent)
                else:
                    run(
                        [str(compiler), "-interp", str(parent_source), *extra, "--"],
                        env,
                        "ok\n",
                    )
                deadline = time.monotonic() + (2 if keep else 0.5)
                while time.monotonic() < deadline:
                    if marker.exists():
                        break
                    time.sleep(0.01)
                if marker.exists() != keep:
                    raise RuntimeError(
                        f"parent-exit cleanup mismatch: native={native}, keep={keep}"
                    )
            finally:
                marker.unlink(missing_ok=True)
    print("passed parent-exit cancellation and opt-out", flush=True)
    for relative, texts in CRASH_FAULTS.items():
        source = ROOT / relative
        commands = [[str(compiler), "-interp", str(source), "--"]]
        if args.native:
            executable = output / source.stem
            run([str(compiler), str(source), "-exe", str(executable)], env)
            commands.append([str(executable)])
        for index, command in enumerate(commands):
            interpreted = index == 0 and relative in INTERPRETER_CHECKED_FAULTS
            expected = ("stack overflow",) if interpreted else texts
            result = subprocess.run(
                command, cwd=ROOT, env=env, text=True, capture_output=True, timeout=45
            )
            if result.returncode == 0 or not all(
                text in result.stderr for text in expected
            ):
                raise RuntimeError(
                    f"expected checked runtime fault: {result.returncode}: {result.stdout}{result.stderr}"
                )
            if interpreted:
                if result.returncode != 1:
                    raise RuntimeError(
                        f"interpreter stack overflow should exit 1: {result.returncode}"
                    )
                continue
            if result.returncode not in {-signal.SIGSEGV, -signal.SIGBUS}:
                raise RuntimeError(
                    "crash handler failed to preserve fatal signal termination"
                )
        print("passed fatal-signal crash report", source.name, flush=True)
    # The BuildCpp negative case writes the fixture and reports the failed C build; run it here, as
    # the stdlib runtime shard that would otherwise produce it may be another CI job.
    (output / "cpp-failure/old").unlink(missing_ok=True)
    subprocess.run(
        [
            str(compiler),
            "-check",
            str(ROOT / "stdlib/BuildCpp/tests/negative/compile.jai"),
        ],
        cwd=ROOT,
        env=env,
        capture_output=True,
        timeout=120,
    )
    if (output / "cpp-failure/old").read_text() != "preserved":
        raise RuntimeError("failed C compilation replaced the existing output")
    leftovers = list(output.rglob("*.build-*")) + list(output.rglob("*.universal-*"))
    if leftovers:
        raise RuntimeError(f"C helper left intermediate directories: {leftovers}")
    mail = [
        sys.executable,
        "-B",
        str(ROOT / "tools/portable/check_portable_mail.py"),
        "--jaic",
        str(compiler),
        "--stdlib",
        str(root),
    ]
    if args.native:
        mail.append("--native")
    try:
        subprocess.run(mail, cwd=ROOT, env=env, check=True)
    except subprocess.CalledProcessError:
        if not args.keep_going:
            raise
        failures.append("SMTP/MIME integration")
    channels = [
        sys.executable,
        "-B",
        str(ROOT / "tools/portable/check_portable_channels.py"),
        "--jaic",
        str(compiler),
        "--stdlib",
        str(root),
    ]
    if args.native:
        channels.append("--native")
    try:
        subprocess.run(channels, cwd=ROOT, env=env, check=True)
    except subprocess.CalledProcessError:
        if not args.keep_going:
            raise
        failures.append("Shared-memory interprocess integration")
    if args.native:
        subprocess.run(
            [
                sys.executable,
                "-B",
                str(ROOT / "tools/portable/check_portable_crash.py"),
                "--jaic",
                str(compiler),
                "--stdlib",
                str(root),
            ],
            cwd=ROOT,
            env=env,
            check=True,
        )
    for target in args.check_target:
        before = len(failures)
        checked = subprocess.run(
            [
                sys.executable,
                str(ROOT / "tools/stdlib/stdlib_runtime.py"),
                "--jaic",
                str(compiler),
                "--modes",
                "check",
                "--platform",
                target.replace("/", "-"),
            ],
            cwd=ROOT,
            env=env,
        )
        target_os, _, cpu = target.partition("/")
        count, problems = cross_check(compiler, target_os, cpu, env, args.jacket)
        for problem in problems:
            print("FAILED:", problem, file=sys.stderr)
        if checked.returncode or problems:
            if not args.keep_going:
                raise RuntimeError(f"target source checks failed: {target}")
            failures.append(f"target {target}")
        print(
            f"checked the stdlib catalogue and {count} module tests for"
            if len(failures) == before
            else "FAILED target source checks for",
            target,
            flush=True,
        )
    if failures:
        raise RuntimeError("Failed checks: " + ", ".join(failures))


if __name__ == "__main__":
    main()
