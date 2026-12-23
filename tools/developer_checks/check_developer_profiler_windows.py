#!/usr/bin/env python3
"""Verify canonical Windows clock SDK ABI/import links; never claim target execution."""
import json
import re
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from developer_checks.dev_common import ROOT, labeled_runner, sha256_file, output_dir
from developer_checks.build_developer_bindings import llvm_prefix, mingw_prefix


run = labeled_runner('Windows profiling SDK check', expected=None, env=None, timeout=60, stdout=True)


def main():
    sdk = mingw_prefix()
    llvm = llvm_prefix()
    fixture = ROOT / "stdlib/Iprof/tests/driven/iprof-windows-clock.c"
    gcc = sdk / "bin/x86_64-w64-mingw32-gcc"
    evidence = {"scope": "original Windows x64 C O0/O2 SDK ABI/executable/import-link checks and arm64 object; no Windows execution or Jai native timing claim", "imports": []}
    expected = {"QueryPerformanceCounter", "QueryPerformanceFrequency", "Sleep"}
    for optimization in [0, 2]:
        executable = output_dir(f"developer-tools-iprof-windows-clock-o{optimization}.exe")
        run([gcc, "-std=c11", f"-O{optimization}", "-Wall", "-Wextra", "-Werror", fixture, "-lkernel32", "-o", executable])
        metadata = run([llvm / "bin/llvm-readobj", "--coff-imports", executable])
        imports = set(re.findall(r"Symbol: (\S+)", metadata))
        if not expected <= imports:
            raise RuntimeError("Profiler clock executable lacks required public SDK imports")
        evidence["imports"].append({"optimization": optimization, "verified": sorted(expected & imports)})
    run([llvm / "bin/clang", "--target=aarch64-w64-windows-gnu", f"--sysroot={sdk / 'x86_64-w64-mingw32'}",
         "-std=c11", "-O2", "-Wall", "-Wextra", "-Werror", "-c", fixture,
         "-o", output_dir("developer-tools-iprof-windows-clock-arm64.obj")])
    evidence["fixture_sha256"] = sha256_file(fixture)
    evidence["sdk_header_sha256"] = {name: sha256_file((sdk / "x86_64-w64-mingw32/include" / name))
                                      for name in ["windows.h", "profileapi.h", "winnt.h"]}
    (output_dir("developer-tools-profiler-windows-evidence.json")).write_text(json.dumps(evidence, indent=2) + "\n", encoding="utf-8")
    print("Windows profiler SDK ABI/import links passed; native timing execution pending")


if __name__ == "__main__":
    main()
