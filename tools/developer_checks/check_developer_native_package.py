#!/usr/bin/env python3
"""Actual relocated Mac native package loading, independent of SDK load paths."""
import os
import json
import platform
import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from developer_checks import build_developer_check
from developer_checks.dev_common import run_checked, ROOT, output_dir
from developer_checks.build_developer_bindings import llvm_prefix


def run(command):
    environment = {key: value for key, value in os.environ.items() if not key.startswith("DYLD_")}
    return run_checked(command, label="Native package regression", expected=None, env=environment).stdout


def main():
    if platform.system() != "Darwin":
        raise RuntimeError("This test requires actual Mac dyld execution")
    # The package holds the Check demangler adapter: build it, so that this check works alone.
    build_developer_check.main()
    prefix = llvm_prefix()
    original = output_dir("developer-tools-package-before")
    relocated = output_dir("developer-tools-package-relocated")
    for directory in [original, relocated]:
        if directory.exists():
            shutil.rmtree(directory)
    private = original / "stdlib/internal/developer-tools"
    clang_dir = private / "clang-bindings"
    check_dir = original / "stdlib/Check/check-native"
    clang_dir.mkdir(parents=True)
    check_dir.mkdir(parents=True)
    source = ROOT / "stdlib/internal/developer-tools"
    shutil.copy2(source / "clang-bindings/developer-tools-clang", clang_dir)
    manifest = json.loads((source / "clang-bindings/runtime-sdk.json").read_text(encoding="utf-8"))
    for name in manifest:
        shutil.copy2(source / "clang-bindings" / name, clang_dir / name)
    shutil.copy2(ROOT / "stdlib/Check/check-native/libdeveloper_tools_check.dylib", check_dir)
    header = original / "original.h"
    header.write_text("typedef struct Original { int value; } Original;\nint original(int value);\n", encoding="utf-8")
    for optimization in [0, 2]:
        run([prefix / "bin/clang", "-std=c11", f"-O{optimization}", "-Wall", "-Wextra", "-Werror",
             "-I", prefix / "include", ROOT / "stdlib/Debug_Info/tests/driven/native-package-probe.c",
             "-o", original / f"probe-o{optimization}"])
    original.rename(relocated)
    private = relocated / "stdlib/internal/developer-tools"
    check_library = relocated / "stdlib/Check/check-native/libdeveloper_tools_check.dylib"
    for optimization in [0, 2]:
        run([relocated / f"probe-o{optimization}", relocated,
             private / "clang-bindings/libclang.dylib", check_library,
             relocated / "original.h"])
    # A new process must fail when the bundled dependency is unavailable; it
    # must not recover through the configured/Homebrew SDK's copy.
    llvm = next(name for name in manifest if name.startswith("libLLVM."))
    required = private / "clang-bindings" / llvm
    hidden = required.with_suffix(".temporarily-unavailable")
    required.rename(hidden)
    try:
        result = subprocess.run([str(relocated / "probe-o0"), str(relocated),
                                 str(private / "clang-bindings/libclang.dylib"),
                                 str(check_library),
                                 str(relocated / "original.h")], capture_output=True, text=True, timeout=90,
                                env={key: value for key, value in os.environ.items() if not key.startswith("DYLD_")}, encoding="utf-8")
        if result.returncode != 2 or llvm not in result.stderr:
            raise RuntimeError("Missing bundled LLVM must fail without recovering through a developer SDK")
    finally:
        hidden.rename(required)
    generated = relocated / "generated.jai"
    run([private / "clang-bindings/developer-tools-clang", relocated / "original.h", generated, "native"])
    if "Original :: struct" not in generated.read_text(encoding="utf-8") or "original ::" not in generated.read_text(encoding="utf-8"):
        raise RuntimeError("Relocated native generator did not emit actual original declarations")
    print("Relocated Mac SDK closure loads from selected package; actual libclang parsing, helper emission and Check demangling passed native O0/O2 without DYLD overrides")


if __name__ == "__main__":
    main()
