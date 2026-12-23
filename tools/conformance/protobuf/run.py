#!/usr/bin/env python3
"""Run Google's protobuf `conformance_test_runner` against `Extensions/Protobuf`.

    python3 tools/conformance/protobuf/run.py                  # fetch, build the runner and the testee, run
    python3 tools/conformance/protobuf/run.py --jaic path/to/jaic --jobs 4

The runner is built from the pinned protobuf release, with the pinned abseil and jsoncpp that its CMake build
would otherwise download, and run, inside the `bench.sandbox` sandbox: no network, no home directory, no
repository. Only the downloads (SHA-256 checked) happen outside it. The testee (`testee.jai`) is built here with
the compiler under test; it generates the test messages from the release's own `.proto` files, speaks the
conformance protocol on stdin and stdout and runs inside the sandbox too, as the runner's child.

The result is compared with `failure_list.txt`: a failure not listed there, and a listed test that now passes,
both fail the run. Tests the testee reports as skipped (the JSPB format and the unstable edition) are counted, not failed.

It runs on macOS and Linux: cmake cannot build the runner inside the Windows sandbox.

Exit status: 0 when the runner reports no unexpected failure and the failure list is current, 1 otherwise.
"""

from __future__ import annotations

import argparse
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path


sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from repo_output import shared_output_dir
from toolkit.cli import add_jaic_argument
from toolkit.download import pinned_archive
from toolkit.repo import stdlib_env
from toolkit.sandboxed import run_sandboxed, sandbox_environment
from toolkit.test_data import source

HERE = Path(__file__).resolve().parent
FAILURE_LIST = HERE / "failure_list.txt"

# The pins are in tools/test-data.toml: name here, `root` there is the folder inside the archive.
SOURCES = {"protobuf": "protobuf-conformance", "abseil": "abseil-cpp", "jsoncpp": "jsoncpp"}
PROTOBUF = source("protobuf-conformance").get("version")

SUMMARY = re.compile(
    r"CONFORMANCE (?:SUITE )?(PASSED|FAILED): (\d+) successes, (\d+) skipped, (\d+) expected failures, "
    r"(\d+) unexpected failures")


def fetch_sources(cache: Path) -> dict[str, Path]:
    """The pinned sources, unpacked under `cache` (nothing in them is run here)."""
    folders = {}
    for name, entry in SOURCES.items():
        pin = source(entry)
        root = pin.get("root")
        folder = cache / root
        if not folder.is_dir():
            pinned_archive(pin.url, pin.sha256, root, folder, cache=cache / f"{root}.tar.gz")
        folders[name] = folder
    return folders


def cmake_generator(os_name: str) -> tuple[str, str]:
    """The cmake generator and its build program. Ninja names its pipes outside `\\\\.\\pipe\\LOCAL\\`, which an
    AppContainer refuses, so Windows builds with `nmake`, from the same Visual Studio tools as the compiler."""
    return ("NMake Makefiles", "nmake") if os_name == "nt" else ("Ninja", "ninja")


def missing_tool(os_name: str, path: str) -> str | None:
    """The first tool the runner's build needs that is not on `path`."""
    needed = ("cmake", cmake_generator(os_name)[1], "cl" if os_name == "nt" else "c++")
    return next((tool for tool in needed if not shutil.which(tool, path=path)), None)


def build_runner(sources: dict[str, Path], work: Path, jobs: int) -> Path:
    """Configure and build `conformance_test_runner` in the sandbox, from the fetched sources only."""
    build = work / "build"
    runner = build / "conformance_test_runner"
    if runner.exists():
        return runner
    scratch = work / "scratch"
    # A Windows build gets a developer prompt's variables, which is where `nmake` and `cl` come from.
    if tool := missing_tool(os.name, sandbox_environment(scratch)["PATH"]):
        install = ("install the Visual Studio C++ tools and CMake" if os.name == "nt"
                   else "install cmake, ninja-build and a C++ compiler")
        raise SystemExit(f"building the protobuf conformance runner needs {tool}; {install}")
    build.mkdir(parents=True, exist_ok=True)
    reads = list(sources.values())
    run_sandboxed(
        ["cmake", "-S", str(sources["protobuf"]), "-B", str(build), "-G", cmake_generator(os.name)[0], "-DCMAKE_BUILD_TYPE=Release",
         "-Dprotobuf_BUILD_CONFORMANCE=ON", "-Dprotobuf_BUILD_TESTS=OFF", "-Dprotobuf_BUILD_SHARED_LIBS=OFF",
         "-Dprotobuf_INSTALL=OFF", f"-DFETCHCONTENT_SOURCE_DIR_ABSL={sources['abseil']}",
         f"-DFETCHCONTENT_SOURCE_DIR_JSONCPP={sources['jsoncpp']}", "-DFETCHCONTENT_FULLY_DISCONNECTED=ON",
         "-DABSL_PROPAGATE_CXX_STD=ON"],
        reads=reads, writes=[build], scratch=scratch, cwd=build)
    run_sandboxed(["cmake", "--build", str(build), "--target", "conformance_test_runner", "-j", str(jobs)],
                  reads=reads, writes=[build], scratch=scratch, cwd=build)
    return runner


def build_testee(jaic: Path, protobuf: Path, out: Path) -> Path:
    """Build `testee.jai` with the compiler under test; the message types come from the release's `.proto` files."""
    out.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(
        [str(jaic), "-O2", str(HERE / "testee.jai"), "-exe", str(out), "-add", f'PROTOBUF_ROOT :: "{protobuf}";'],
        check=True, env=stdlib_env())
    return out


def run_suite(runner: Path, testee: Path, work: Path) -> tuple[subprocess.CompletedProcess, Path]:
    """Run the suite in the sandbox; returns the process (check off) and the folder it wrote its reports to."""
    out = work / "out"
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir(parents=True)
    scratch = work / "scratch"
    done = run_sandboxed(
        [str(runner), "--maximum_edition", "2024", "--enforce_recommended", "--failure_list", str(FAILURE_LIST),
         "--output_dir", str(out), str(testee)],
        reads=[runner.parent, testee.parent, FAILURE_LIST], writes=[out], scratch=scratch, cwd=out,
        check=False, capture=True)
    return done, out


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    add_jaic_argument(parser, profile="release")
    parser.add_argument("--jobs", type=int, default=0, help="build parallelism (default: all cores)")
    parser.add_argument("--work", type=Path, default=shared_output_dir("upstream-suites", "protobuf"),
                        help="where the sources, the runner build and the output go")
    args = parser.parse_args()
    if sys.platform == "win32":
        raise SystemExit("the protobuf conformance suite needs macOS or Linux: cmake cannot build its runner inside "
                         "the Windows sandbox")
    jobs = args.jobs or os.cpu_count() or 2

    sources = fetch_sources(args.work / "sources")
    runner = build_runner(sources, args.work, jobs)
    testee = build_testee(args.jaic, sources["protobuf"], args.work / "testee" / "testee")
    done, out = run_suite(runner, testee, args.work)
    sys.stdout.write(done.stdout)
    sys.stderr.write(done.stderr)
    (args.work / "last-run.log").write_text(done.stdout + done.stderr, newline="\n", encoding="utf-8")

    # The runner prints one summary for the binary and JSON suite and one for the text format suite.
    summaries = SUMMARY.findall(done.stdout + done.stderr)
    if not summaries:
        print("protobuf conformance: the runner printed no summary", file=sys.stderr)
        return 1
    passed, skipped, expected, unexpected = (sum(int(row[index]) for row in summaries) for index in range(1, 5))
    print(f"protobuf {PROTOBUF}: {passed} passed, {skipped} skipped, {expected} expected failures, "
          f"{unexpected} unexpected failures")
    return 0 if unexpected == 0 and done.returncode == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
