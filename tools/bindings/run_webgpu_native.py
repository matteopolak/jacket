#!/usr/bin/env python3
"""Run native WebGPU primitive, window or UI image tests:
headless/window live in stdlib/Extensions/WebGPU/tests/driven; --test ui-images runs
stdlib/Extensions/UI/tests/driven/images.jai through the production UI renderer, and --test ui-gpu runs
stdlib/Extensions/UI/tests/driven/gpu.jai (the texture pane, shapes and shared GPU drawn offscreen).
interpreted (`jaic -interp`, which loads the shared wgpu-native) and built (`jaic`, which links
the static one), on this host's GPU or a software adapter (Mesa's lavapipe on Linux, WARP on
Windows).

    python3 tools/bindings/run_webgpu_native.py --jaic target/debug/jaic [--require-adapter] [--platform windows-arm64]
    xvfb-run -a python3 tools/bindings/run_webgpu_native.py --jaic target/debug/jaic --test window --frames 120

Fetches the pinned wgpu-native first (tools/bindings/fetch_wgpu_native.py). The test exits 77 when the
host has no adapter; each mode then tries again asking for the fallback (software) adapter.
Without --require-adapter, no adapter at all is a skip (macOS runners are VMs that may have no
Metal device); with it, a failure. The window test opens a Window_Creation window and presents
--frames frames to its surface, so it needs a display (Xvfb on Linux CI); it exits 2 when it
cannot open a window. See docs/maintainers/changing/extensions/webgpu.md#tests.
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from native_libs.build_native_libs import output_dir
import repo_output
from repo_output import host_platform
from fetch_wgpu_native import fetch
from toolkit.process import run as toolkit_run
from toolkit.repo import ROOT

TESTS = {
    name: ROOT / "stdlib/Extensions/WebGPU/tests/driven" / f"{name}.jai"
    for name in ("headless", "window")
}
TESTS["ui-images"] = ROOT / "stdlib/Extensions/UI/tests/driven/images.jai"
TESTS["ui-gpu"] = ROOT / "stdlib/Extensions/UI/tests/driven/gpu.jai"
NO_ADAPTER = 77
# A run that hangs (a present that never returns) fails instead of using up the job.
TIMEOUT = 600


def run(command: list[str]) -> int:
    try:
        return toolkit_run(command, cwd=ROOT, timeout=TIMEOUT, check=False, echo=False).returncode
    except subprocess.TimeoutExpired:
        print(f"timed out after {TIMEOUT} s", flush=True)
        return 124


def attempt(command: list[str], label: str, args: list[str]) -> tuple[int, str]:
    """Run the test, then once more on the fallback adapter if there was none.

    Returns the exit status and the adapter the run used: "" for the host's own, " (fallback adapter)".
    """
    for extra in ([], ["fallback"]):
        used = " (fallback adapter)" if extra else ""
        print(f"--- {label}{used}", flush=True)
        if extra:
            print("no adapter on the host's own GPU; asking for the fallback adapter", flush=True)
        program_args = args + extra
        if program_args and "-interp" in command:
            program_args = ["--", *program_args]
        status = run(command + program_args)
        if status != NO_ADAPTER:
            return status, used
    return NO_ADAPTER, ""


def main() -> int:
    ap = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    ap.add_argument("--jaic", required=True, type=Path)
    ap.add_argument(
        "--platform",
        help="<os>-<arch> of the wgpu-native to fetch (default: this host)",
    )
    ap.add_argument(
        "--require-adapter", action="store_true", help="fail when no adapter exists"
    )
    ap.add_argument(
        "--test",
        choices=sorted(TESTS),
        default="headless",
        help="the test program (default: headless)",
    )
    ap.add_argument(
        "--frames", type=int, help="frames the window test presents (its default: 60)"
    )
    ap.add_argument(
        "--out",
        type=Path,
        help="where the built test goes (default: target/webgpu-<test>)",
    )
    args = ap.parse_args()
    test = TESTS[args.test]
    out = args.out or repo_output.output_dir(f"webgpu-{args.test}")
    program_args = ["frames", str(args.frames)] if args.frames else []
    plat = args.platform or host_platform()
    libs = output_dir(plat)
    fetch(plat, libs)
    os.environ["JAIC_NATIVE_LIBS"] = str(libs)
    jaic = str(args.jaic.resolve())
    exe = out.with_suffix(".exe") if plat.startswith("windows") else out
    out.parent.mkdir(parents=True, exist_ok=True)

    results = {
        "jaic -interp": attempt(
            [jaic, str(test), "-interp"], "jaic -interp", program_args
        )
    }
    built = run([jaic, str(test), "-exe", str(out)])
    results["jaic (native)"] = (
        attempt([str(exe)], "built executable", program_args) if built == 0 else (built, "")
    )

    failed = False
    for mode, (status, used) in results.items():
        if status == 0:
            print(f"{mode}: passed{used}")
        elif status == NO_ADAPTER and not args.require_adapter:
            print(f"{mode}: skipped, no WebGPU adapter on this host")
        else:
            failed = True
            print(f"{mode}: FAILED (exit {status})")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
