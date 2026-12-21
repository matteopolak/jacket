#!/usr/bin/env python3
"""Generated Objective-C method wrappers, sending messages to a class an Objective-C runtime library registers.

The generator writes them and they type-check for macOS on both CPUs on every host; the round trip runs on macOS.
"""
import os
import platform
import shutil

import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from developer_checks.dev_common import ENV, JAIC, labeled_runner
from developer_checks.driven_sources import driven
from repo_output import output_dir


def main():
    work = output_dir("objc-wrapper")
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True, exist_ok=True)
    env = dict(ENV, JAIC_NATIVE_LIBS=os.pathsep.join(filter(None, [str(work), ENV.get("JAIC_NATIVE_LIBS")])))
    run = labeled_runner("Objective-C wrappers", env=env, timeout=180)

    # The consumer #loads the generated file from its own folder.
    generated = work / "generated-objc.jai"
    variants = work / "variants.jai"
    consumer = work / "roundtrip.jai"
    consumer.write_text(driven("bindings-objc-roundtrip.jai").read_text(encoding="utf-8"), encoding="utf-8")
    run([JAIC, driven("bindings-objc-wrapper.jai"), "-interp", "--", generated, variants], "ok\n")

    for cpu in ["x64", "arm64"]:
        run([JAIC, variants, "-check", "-os", "macos", "-cpu", cpu])
        run([JAIC, consumer, "-check", "-os", "macos", "-cpu", cpu])

    if platform.system() != "Darwin":
        print("Objective-C wrappers generated and type-checked for macOS; the round trip needs a macOS host")
        return

    run(["cc", "-std=c11", "-Wall", "-Wextra", "-Werror", "-dynamiclib", driven("bindings-objc-native.c"),
         "-lobjc", "-o", work / "libindependent_objc.dylib"])
    run([JAIC, consumer, "-interp"], "ok\n")
    for optimization in [0, 2]:
        executable = work / f"roundtrip-o{optimization}"
        run([JAIC, consumer, f"-O{optimization}", "-exe", executable])
        run([executable], "ok\n")
    print("Objective-C instance and class method wrappers sent messages to a runtime-registered class "
          "(interpreter, native O0/O2)")


if __name__ == "__main__":
    main()
