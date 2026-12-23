#!/usr/bin/env python3
"""Run the unittest suites under tools/: one `unittest discover` per folder and pattern, in parallel.

tools/ has no __init__.py, so a plain `discover -s tools` never descends into the subfolders. Every folder, at
any depth, holding a matching file is discovered on its own (unittest puts that folder on sys.path, so a test
imports its siblings by bare name), through tools/discover_tests.py so `tools/` is on the import path and cross-folder
imports are folder-qualified (`from toolkit.download import fetch`), exactly as they are when a script runs directly.

    python3 tools/run_tests.py                                  # every test_*.py
    python3 tools/run_tests.py -p 'test_sdl*.py' -v             # only the matching files, verbosely
    python3 tools/run_tests.py -p test_a.py -p test_b.py        # several patterns, one run
    python3 tools/run_tests.py ci binding_providers -j 1         # only these folders, one at a time
    python3 tools/run_tests.py -p tools/ci/test_pins.py         # a pattern may be a path: that folder's file

A folder runs in its own process and is killed after `--timeout` seconds (FOLDER_TIMEOUTS raises the limit of
the slow ones). Folders that need prepared inputs have a fixture (FIXTURES below): it runs once, in the worker
that needs it, and only when a selected file in that folder uses it; a fixture that cannot be satisfied fails
the folder, naming the fix. `--skip FOLDER` deselects a folder
on purpose.
"""

from __future__ import annotations

import argparse
import fnmatch
import os
import re
import subprocess
import sys
import tempfile
import threading
import time
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from pathlib import Path

from toolkit.process import NEW_GROUP, kill_tree
from toolkit.repo import dev_script, jaifmt_path

TOOLS = Path(__file__).resolve().parent
NO_TESTS_RAN = 5  # unittest's exit status when a folder has no file matching the pattern
DEFAULT_TIMEOUT = 900  # seconds one folder's tests may take
FOLDER_TIMEOUTS = {"binding_providers": 1800, "stdlib": 1800, "ci": 1800}


class FixtureError(Exception):
    """A folder's fixture cannot be satisfied here; the message says why. The folder fails, so a missing input
    never passes as a quiet skip. Deselect the folder with `--skip` when it is not wanted."""


def sdl_environment() -> dict[str, str]:
    """The SDL tests need hash-pinned header inputs (tools/bindings/prepare_sdl_python_tests.py); CI prepares
    them first. Do it here when the caller has not, caching the download under target/."""
    if os.environ.get("SDL_TEST_TMPDIR"):
        return {}
    prepare = TOOLS / "bindings" / "prepare_sdl_python_tests.py"
    scratch = str(Path(tempfile.mkdtemp(prefix="sdl-python-")).resolve())  # /var is a symlink on macOS
    cache = TOOLS.parent / "target" / "sdl-python-cache"
    result = subprocess.run(
        [sys.executable, str(prepare), "--scratch", scratch, "--cache", str(cache)],
        text=True,
        capture_output=True, encoding="utf-8",
    )
    if result.returncode:
        raise FixtureError(
            "could not prepare the SDL test inputs (needs network access for the pinned headers; "
            "set SDL_TEST_TMPDIR to prepared inputs):\n" + result.stderr[-400:]
        )
    return dict(line.split("=", 1) for line in result.stdout.splitlines() if "=" in line)


def formatter() -> dict[str, str]:
    """The generator tests format with the repository jaifmt (tools/generators/jai_codegen.py). Build it when it
    is missing, as `tools/dev/dev.py fmt` does."""
    wanted = jaifmt_path()
    if wanted.is_file():
        return {}
    try:
        dev_script().ensure_jaifmt(str(os.cpu_count() or 1))
    except (Exception, SystemExit) as error:
        raise FixtureError(f"{wanted} is missing and could not be built ({error})") from error
    if not wanted.is_file():
        raise FixtureError(f"{wanted} is missing")
    return {}


@dataclass(frozen=True)
class Fixture:
    """Prepares a folder's tests: `prepare()` returns environment variables for them, or raises FixtureError. It runs
    when a selected file matching one of `files` is in the folder."""

    files: tuple[str, ...]
    prepare: Callable[[], dict[str, str]]


FIXTURES = {
    "bindings": Fixture(("test_sdl*.py",), sdl_environment),
    "generators": Fixture(("test_*.py",), formatter),
}


def split_path(pattern: str) -> tuple[str | None, str]:
    """A pattern given as a path (`tools/ci/test_a.py`, `ci/test_a.py`) as the folder it names, relative to tools/,
    and the file pattern; a bare file pattern names no folder."""
    if "/" not in pattern:
        return None, pattern
    directory, _, name = pattern.rpartition("/")
    parts = [part for part in directory.split("/") if part not in ("", ".")]
    if parts[:1] == ["tools"]:
        parts = parts[1:]
    return ("/".join(parts) or "tools"), name


def folders(pattern: str = "test_*.py") -> list[Path]:
    """tools/ itself and every subfolder (at any depth) holding a file that matches `pattern`."""
    found = []
    for directory, names, files in os.walk(TOOLS):
        names[:] = sorted(n for n in names if not n.startswith(("_", ".")))
        if any(fnmatch.fnmatch(f, pattern) for f in files):
            found.append(Path(directory))
    return found


def label(folder: Path) -> str:
    if folder == TOOLS:
        return "tools"
    return folder.relative_to(TOOLS).as_posix() if folder.is_relative_to(TOOLS) else folder.name


@dataclass
class Outcome:
    name: str
    tests: int = 0
    seconds: float = 0.0
    status: str = "ok"  # ok | failed | timeout
    output: str = ""


class Fixtures:
    """Each folder's fixture, run at most once however many tasks need it."""

    def __init__(self, table: dict[str, Fixture]):
        self.table = table
        self.lock = threading.Lock()
        self.results: dict[str, dict[str, str] | FixtureError] = {}

    def environment(self, folder: Path, patterns: list[str]) -> dict[str, str]:
        fixture = self.table.get(folder.name)
        if fixture is None or folder == TOOLS:
            return {}
        selected = [f.name for f in folder.glob("*.py") if any(fnmatch.fnmatch(f.name, p) for p in patterns)]
        if not any(fnmatch.fnmatch(name, wanted) for name in selected for wanted in fixture.files):
            return {}
        with self.lock:  # one at a time: a fixture may download or build
            if folder.name not in self.results:
                try:
                    self.results[folder.name] = fixture.prepare()
                except FixtureError as skip:
                    self.results[folder.name] = skip
            result = self.results[folder.name]
        if isinstance(result, FixtureError):
            raise result
        return result


def run_process(command: list[str], env: dict[str, str], timeout: float) -> tuple[int | None, str, str]:
    """(status, stdout, stderr); status None when the process had to be killed after `timeout` seconds. The
    whole process group goes, so a test's own children do not keep the pipes open."""
    process = subprocess.Popen(
        command,
        env=env,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        **NEW_GROUP,
    )
    try:
        out, err = process.communicate(timeout=timeout)
        return process.returncode, out, err
    except subprocess.TimeoutExpired:
        kill_tree(process)
        out, err = process.communicate()
        return None, out or "", err or ""


def run_task(
    folder: Path,
    pattern: str,
    verbose: bool,
    timeout: float | None,
    fixtures: Fixtures,
    patterns: list[str],
    env: dict[str, str],
) -> Outcome:
    name = label(folder) + (f" ({pattern})" if len(patterns) > 1 else "")
    started = time.monotonic()
    try:
        env = dict(env, **fixtures.environment(folder, patterns))
    except FixtureError as skip:
        return Outcome(
            name,
            status="failed",
            output=f"run_tests.py: {label(folder)} cannot run: {skip}\nFix that, or deselect the folder with `--skip {folder.name}`.\n",
        )
    limit = timeout or FOLDER_TIMEOUTS.get(folder.name, DEFAULT_TIMEOUT)
    command = [sys.executable, str(TOOLS / "discover_tests.py"), "-s", str(folder), "-p", pattern]
    if verbose:
        command.append("-v")
    code, out, err = run_process(command, env, limit)
    outcome = Outcome(name, seconds=time.monotonic() - started, output=out + err)
    ran = re.search(r"^Ran (\d+) tests?", err, re.M)
    outcome.tests = int(ran.group(1)) if ran else 0
    if code is None:
        outcome.status = "timeout"
        outcome.output += f"\nrun_tests.py: {name} killed after {limit:.0f} s\n"
    elif code not in (0, NO_TESTS_RAN):
        outcome.status = "failed"
    return outcome


def run_all(
    patterns: list[str],
    only: list[str],
    jobs: int,
    verbose: bool,
    timeout: float | None,
    table: dict[str, Fixture] | None = None,
    base_env: dict[str, str] | None = None,
    skip: list[str] | None = None,
) -> list[Outcome]:
    base = dict(os.environ if base_env is None else base_env)
    fixtures = Fixtures(FIXTURES if table is None else table)
    plain = [split_path(given)[1] for given in patterns]
    tasks = []
    for given in patterns:
        directory, pattern = split_path(given)
        for folder in folders(pattern):
            if directory is not None and label(folder) != directory:
                continue
            if skip and (label(folder) in skip or folder.name in skip):
                continue
            if not only or label(folder) in only or folder.name in only:
                tasks.append((folder, pattern))
    # The slowest folders start first so they overlap the rest instead of ending the run alone.
    tasks.sort(key=lambda task: -FOLDER_TIMEOUTS.get(task[0].name, 0))
    outcomes = []
    with ThreadPoolExecutor(max_workers=max(1, jobs)) as pool:
        futures = [pool.submit(run_task, folder, pattern, verbose, timeout, fixtures, plain, base) for folder, pattern in tasks]
        for future in futures:
            outcome = future.result()
            outcomes.append(outcome)
            report(outcome, verbose)
    return outcomes


def report(outcome: Outcome, verbose: bool) -> None:
    """A folder's output goes out whole, when it finishes: always for a failure, otherwise with -v."""
    if outcome.status != "ok" or verbose:
        sys.stdout.write(f"=== {outcome.name}: {outcome.status} ===\n{outcome.output}")
        if outcome.output and not outcome.output.endswith("\n"):
            sys.stdout.write("\n")
    else:
        print(f"ok {outcome.name}: {outcome.tests} tests in {outcome.seconds:.1f} s")
    sys.stdout.flush()


def unmatched(patterns: list[str]) -> list[str]:
    """The `-p` patterns that name no test file at all, so a renamed file cannot go unrun unnoticed."""
    found = []
    for given in patterns:
        directory, pattern = split_path(given)
        if not any(directory is None or label(folder) == directory for folder in folders(pattern)):
            found.append(given)
    return found


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("folders", nargs="*", help="only these folders (as tools/<name>; default all)")
    parser.add_argument("-p", "--pattern", action="append", help="test file pattern (repeatable; default test_*.py)")
    parser.add_argument("--skip", action="append", default=[], metavar="FOLDER", help="deselect this folder (repeatable); a folder with missing inputs otherwise fails")
    parser.add_argument("-v", "--verbose", action="store_true", help="print every folder's output, not only failures'")
    parser.add_argument("-j", "--jobs", type=int, default=min(4, os.cpu_count() or 1), help="folders to run at once (default %(default)s)")
    parser.add_argument("--timeout", type=float, help="seconds before a folder's process is killed (default %d, longer for the slow folders)" % DEFAULT_TIMEOUT)
    args = parser.parse_args(argv)
    missing = unmatched(args.pattern or [])
    if missing:
        print(f"tools/run_tests.py: no test file matches {', '.join(missing)}", file=sys.stderr)
        return 1
    outcomes = run_all(args.pattern or ["test_*.py"], args.folders, args.jobs, args.verbose, args.timeout, skip=args.skip)
    total = sum(o.tests for o in outcomes)
    failed = [o.name for o in outcomes if o.status in ("failed", "timeout")]
    print(
        f"tools/run_tests.py: {total} tests; failed folders: {', '.join(failed) or 'none'}"
        + (f"; deselected: {', '.join(args.skip)}" if args.skip else "")
    )
    return 1 if failed or total == 0 else 0


if __name__ == "__main__":
    sys.exit(main())
