#!/usr/bin/env python3
"""Focused verification for this worker's supported paths, using source-built tools.

This does not claim integrated renderer, physical-device or cross-host conformance.
The macOS clipboard case writes and empties the actual host clipboard.
"""

import argparse
import os
from pathlib import Path
import platform
import subprocess
import sys
from window_render_tests import WINDOW_RENDER_TESTS
sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT
from repo_output import output_dir
from toolkit.cli import add_jaic_argument


def clipboard_guard(env):
    """The macOS program that runs a clipboard test and then restores the user's clipboard
    (`JAIC_CLIPBOARD_GUARD`, built by tools/native_libs/ci_native_deps.sh); empty elsewhere."""
    if sys.platform != "darwin":
        return []
    guard = env.get("JAIC_CLIPBOARD_GUARD")
    if not guard or not Path(guard).is_file() or not os.access(guard, os.X_OK):
        raise SystemExit("the macOS clipboard case needs JAIC_CLIPBOARD_GUARD to restore the clipboard")
    return [str(Path(guard).resolve())]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    add_jaic_argument(parser, required=True)
    parser.add_argument("--stdlib", type=Path, default=output_dir("window-integration-stdlib"))
    parser.add_argument("--native-libs", type=Path, default=output_dir("window-native"))
    parser.add_argument("--font", type=Path, help="caller-provided scalable font asset; never copied into the repository")
    args = parser.parse_args()
    compiler = args.jaic.resolve(strict=True)
    native_search = list(dict.fromkeys([str(args.native_libs.resolve(strict=True)),
                                       *filter(None, os.environ.get("JAIC_NATIVE_LIBS", "").split(os.pathsep))]))
    env = dict(os.environ, JAIC_STDLIB=str(args.stdlib.resolve()),
               JAIC_NATIVE_LIBS=os.pathsep.join(native_search))
    output = output_dir("window-test-binaries")
    output.mkdir(parents=True, exist_ok=True)
    count = 0
    failures = []

    def test_source(name):
        module = {"signed-native-fields": "Input", "texture-packing": "Simp",
                  "glyph-atlas": "Simp", "macos-events": "Window_Creation",
                  "macos-window": "Window_Creation", "windows-device-decoding": "Input"}.get(name)
        if module:
            return ROOT / f"stdlib/{module}/tests/{name}.jai"
        return ROOT / WINDOW_RENDER_TESTS[name]

    def run(command, expected=None, restore_clipboard=False):
        nonlocal count
        prefix = clipboard_guard(env) if restore_clipboard else []
        child_env = dict(env, JAIC_TEST_CHILD_TIMEOUT_MS="60000") if prefix else env
        result = subprocess.run([*prefix, *map(str, command)], cwd=ROOT, env=child_env,
                                capture_output=True, text=True, timeout=90 if prefix else 60, encoding="utf-8")
        if result.returncode or result.stderr or (expected is not None and result.stdout != expected):
            failures.append(f'{command}\nexit {result.returncode}\n{result.stdout}{result.stderr}')
            return False
        count += 1
        return True

    host = ["srgb", "mapping", "bitmap-codec", "signed-native-fields", "keymap-behavior", "mipmap", "font-effects"]
    if platform.system() in {"Darwin", "Windows"}:
        host.append("clipboard-host")
    if args.font:
        host.append("font-public")
        host.append("glyph-atlas")
        host.append("dynamic-font")
        if platform.system() == "Darwin":
            host.append("render-driver")
    if platform.system() == "Windows":
        host.append("windows-events")
        host.append("windows-committed-text")
        host.append("windows-render-events")
        host.append("windows-class-parameters")
        host.append("windows-layout-keys")
        host.append("windows-render-lifecycle")
        host.append("windows-render-public")
        host.append("windows-device-notifications")
        host.append("windows-pointer")
        host.append("public-window")
    if platform.system() == "Darwin":
        host.append("macos-window")
        host.append("macos-events")
        host.append("public-window")
        host.append("texture-driver")
        host.append("texture-colorspace")
        host.append("shader-driver")
        host.append("depth-driver")
        host.append("window-render-host")
    for name in host:
        source = test_source(name)
        parameters = [args.font.resolve()] if name in {"font-public", "glyph-atlas", "dynamic-font", "render-driver"} else []
        program_args = ["--", *parameters] if parameters else []
        before = len(failures)
        run([compiler, source, "-interp", "-I", args.stdlib, *program_args], "ok\n", restore_clipboard=name == "clipboard-host")
        for optimization in ["O0", "O2"]:
            binary = output / f"{name}-{optimization}"
            if run([compiler, source, f"-{optimization}", "-exe", binary, "-I", args.stdlib]):
                run([binary, *parameters], "ok\n", restore_clipboard=name == "clipboard-host")
        outcome = "passed" if len(failures) == before else "FAILED"
        print(f"{outcome} host interpreter and native O0/O2: {name}", flush=True)

    linux = ["types", "portable", "callback-types", "keycodes", "bitmap-codec", "gamepad-virtual", "gamepad-shared-sdk", "texture-packing", "simp-none", "font-effects"]
    for name in linux:
        source = test_source(name)
        passed = run([compiler, source, "-interp", "-os", "linux", "-I", args.stdlib], "ok\n")
        print(f"{'passed' if passed else 'FAILED'} Linux-target interpreter: {name}", flush=True)

    if args.font:
        passed = run([compiler, ROOT / "stdlib/Simp/tests/font-public.jai", "-interp", "-os", "linux",
                      "-I", args.stdlib, "--", args.font.resolve()], "ok\n")
        print(f"{'passed' if passed else 'FAILED'} public font facade with native FreeType (Linux-target interpreter)", flush=True)

    for os_name in ["linux", "windows"]:
        for cpu in ["x64", "arm64"]:
            cases = ["types", "callback-types", "keycodes", "window-types", "texture-signatures", "simp-none", "public-window", "keymap-behavior"]
            cases += ["evdev-signatures", "font-effects"] if os_name == "linux" else ["clipboard-host", "windows-queries", "windows-events", "windows-committed-text", "windows-render-events", "windows-class-parameters", "windows-layout-keys", "windows-render-lifecycle", "windows-render-public", "windows-wgl-driver", "windows-device-notifications", "windows-device-decoding", "windows-pointer", "font-public", "font-effects"]
            for name in cases:
                run([compiler, test_source(name), "-check", "-os", os_name,
                     "-cpu", cpu, "-I", args.stdlib])
            if os_name == "windows":
                run([compiler, ROOT / "stdlib/Simp/tests/font-public.jai", "-check", "-no_dce",
                     "-os", os_name, "-cpu", cpu, "-I", args.stdlib])
    # The packet assertions of windows-device-decoding run natively in the Windows stdlib runtime shards. A
    # cross build's `#run` executes on the host twin, which sees the host's Windows module, so the cross
    # builds above only type-check it.
    for case, member in [("private-helper-negative", "pack_bitmap"), ("private-atlas-negative", "atlas_create_page")]:
        visibility = subprocess.run([str(compiler), str(ROOT / WINDOW_RENDER_TESTS[case]),
                                     "-check", "-os", "linux", "-I", str(args.stdlib)],
                                    cwd=ROOT, env=env, capture_output=True, text=True, timeout=60, encoding="utf-8")
        if visibility.returncode != 1 or visibility.stdout or f"unknown identifier `{member}`" not in visibility.stderr:
            failures.append(f"private-helper visibility regression: {visibility.stdout}{visibility.stderr}")
        else:
            count += 1
    checked_cast = subprocess.run([str(compiler), str(ROOT / "stdlib/Basic/tests/checked-narrow-cast.jai"),
                                   "-interp", "-I", str(args.stdlib)],
                                  cwd=ROOT, env=env, capture_output=True, text=True, timeout=60, encoding="utf-8")
    if checked_cast.returncode != 1 or checked_cast.stdout or "cast of 65416 to `s16` overflows" not in checked_cast.stderr:
        failures.append(f"checked narrowing regression: {checked_cast.stdout}{checked_cast.stderr}")
    else:
        count += 1
    unsupported = subprocess.run([str(compiler), str(ROOT / "stdlib/Keymap/tests/negative/meta-persistence.jai"),
                                  "-interp", "-I", str(args.stdlib)], cwd=ROOT, env=env,
                                 capture_output=True, text=True, timeout=60, encoding="utf-8")
    if unsupported.returncode == 0 or unsupported.stdout or "keymap persistence grammar has no Meta modifier prefix" not in unsupported.stderr:
        failures.append(f"unsupported Meta persistence diagnostic regression: {unsupported.stdout}{unsupported.stderr}")
    else:
        count += 1
    print(f"{count} focused compiler/program invocations passed; {len(failures)} failed", flush=True)
    if failures:
        raise RuntimeError("\n\n".join(failures))


if __name__ == "__main__":
    main()
