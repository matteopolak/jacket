#!/usr/bin/env python3
"""Build the independent Windows fault backend against public native SDK headers."""

import argparse
import os
from pathlib import Path
import platform
import subprocess
import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit import llvm
from toolkit.host import require_tool
from toolkit.repo import ROOT
from repo_output import output_dir


def build_static(compiler, target, source, directory, native):
    """`platform_io_windows_crash.lib`: the same source as an archive, with DbgHelp as a default library."""
    objects = output_dir("windows-crash-runtime")
    objects.mkdir(parents=True, exist_ok=True)
    obj = objects / "platform_io_windows_crash.obj"
    # `-DJAI_STATIC_CRASH_RUNTIME` makes the object ask the linker for dbghelp; the DLL links it itself.
    define = ["-DJAI_STATIC_CRASH_RUNTIME"] if native else []
    subprocess.run(
        [
            compiler,
            *target,
            "-std=c11",
            "-c",
            "-O2",
            "-Wall",
            "-Wextra",
            "-Werror",
            *define,
            str(source),
            "-o",
            str(obj),
        ],
        cwd=ROOT,
        check=True,
    )
    if native:
        archive = directory / "platform_io_windows_crash.lib"
        archive.unlink(missing_ok=True)
        tool = llvm.require("llvm-lib")
        subprocess.run([tool, f"/OUT:{archive}", str(obj)], cwd=ROOT, check=True)
    else:
        archive = directory / "libplatform_io_windows_crash.a"
        archive.unlink(missing_ok=True)
        subprocess.run(
            [llvm.require("llvm-ar"), "rcs", str(archive), str(obj)],
            cwd=ROOT,
            check=True,
        )
    print(f"built the static crash runtime: {archive}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--stdlib", type=Path, required=True)
    parser.add_argument("--cpu", choices=["x64", "arm64"], default="x64")
    parser.add_argument(
        "--compiler",
        help="native C compiler; defaults to clang on Windows, else the target MinGW gcc",
    )
    parser.add_argument(
        "--import-library",
        action="store_true",
        help="leave the DLL's import library as platform_io_windows_crash.lib (programs then need the "
        "DLL at run time) instead of the static archive that programs link in by default; the DLL "
        "is built either way for the interpreter",
    )
    args = parser.parse_args()
    static = not args.import_library
    stdlib = args.stdlib.resolve(strict=True)
    if not stdlib.is_relative_to(ROOT):
        parser.error(
            "build outputs must stay in this checkout; use a local staged stdlib"
        )
    directory = stdlib / "internal/runtime/crash-native"
    directory.mkdir(parents=True, exist_ok=True)
    source = ROOT / "stdlib/internal/runtime/crash-native" / "runtime-windows.c"
    native = os.name == "nt"
    if native:
        compiler = args.compiler or "clang"
        triple = "aarch64" if args.cpu == "arm64" else "x86_64"
        target = [f"--target={triple}-pc-windows-msvc"]
        import_library = directory / "platform_io_windows_crash.lib"
        if static:
            # The static archive takes the import library's name, so the import library goes elsewhere.
            scratch = output_dir("windows-crash-runtime")
            scratch.mkdir(parents=True, exist_ok=True)
            import_library = scratch / "platform_io_windows_crash.lib"
        linker = [f"-Wl,/IMPLIB:{import_library}"]
    else:
        prefix = "aarch64" if args.cpu == "arm64" else "x86_64"
        compiler = args.compiler or require_tool(
            prefix + "-w64-mingw32-gcc",
            "install MinGW-w64 or llvm-mingw, or pass --compiler",
        )
        target = []
        import_library = directory / "libplatform_io_windows_crash.dll.a"
        linker = [f"-Wl,--out-implib,{import_library}"]
    output = directory / "platform_io_windows_crash.dll"
    subprocess.run(
        [
            compiler,
            *target,
            "-std=c11",
            "-shared",
            "-O2",
            "-Wall",
            "-Wextra",
            "-Werror",
            str(source),
            "-o",
            str(output),
            *linker,
            "-ldbghelp",
        ],
        cwd=ROOT,
        check=True,
    )
    if static:
        build_static(compiler, target, source, directory, native)
    print(
        f"built Windows {args.cpu} exception diagnostics from source on {platform.system()}: {output}"
    )


if __name__ == "__main__":
    main()
