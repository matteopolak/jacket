#!/usr/bin/env python3
"""Build only this worker's independent native Debug helper in this worktree."""
from pathlib import Path
import os
import platform
import subprocess
import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from developer_checks.dev_common import ROOT, sha256_bytes, sha256_file


DIRECTORY = ROOT / "stdlib/Debug/debug-native"
# What the built helper was compiled from, written after it.
STAMP = DIRECTORY / "helper-sources.sha256"
LIBRARIES = {"Darwin": "libdeveloper_tools_debug.dylib", "Linux": "libdeveloper_tools_debug.so",
             "Windows": "developer_tools_debug.dll"}


def source_hash(directory=DIRECTORY, script=Path(__file__)):
    """One hash over the names and contents of the helper's sources and of this script."""
    # runtime-windows.c also includes a header of the runtime's crash provider.
    shared = directory / "../../internal/runtime/crash-native/windows-symbol-folders.h"
    sources = [*sorted(directory.glob("*.[ch]")), *([shared] if shared.is_file() else []), script]
    return sha256_bytes("".join(f"{path.name} {sha256_file(path)}\n" for path in sources).encode())


def stale(directory=DIRECTORY, script=Path(__file__), system=platform.system()):
    """Why the helper in `directory` is not what these sources build, or None."""
    library = LIBRARIES.get(system)
    stamp = directory / STAMP.name
    if library is None:
        return None
    if not (directory / library).is_file():
        return f"{library} is not there"
    if not stamp.is_file() or stamp.read_text(encoding="utf-8").strip() != source_hash(directory, script):
        return f"{library} was built from other sources than these"
    return None


def main():
    if sys.argv[1:] == ["--check"]:
        if reason := stale():
            sys.exit(reason)
        return
    build()
    STAMP.write_text(source_hash() + "\n", encoding="utf-8", newline="\n")


def build():
    directory = DIRECTORY
    system = platform.system()
    prefix = os.environ.get("DEVELOPER_TOOLS_LLVM_PREFIX")
    compiler = str(Path(prefix) / "bin/clang") if prefix else "clang"
    if system == "Darwin":
        flags = ["-dynamiclib"]
    elif system == "Linux":
        flags = ["-shared", "-fPIC"]
    elif system == "Windows":
        output = directory / LIBRARIES[system]
        subprocess.run([compiler, "-std=c11", "-O2", "-fno-omit-frame-pointer", "-Wall", "-Wextra", "-Werror",
                        "-shared", str(directory / "runtime-windows.c"), "-ldbghelp", "-lkernel32", "-luser32", "-ladvapi32", "-o", str(output)],
                       cwd=ROOT, check=True)
        return
    else:
        raise RuntimeError("Native Debug helper currently supports macOS/Linux/Windows hosts")
    subprocess.run([compiler, "-std=c11", "-O2", "-fno-omit-frame-pointer", "-Wall", "-Wextra", "-Werror",
                    *flags, str(directory / "runtime.c"), "-o", str(directory / LIBRARIES[system])],
                   cwd=ROOT, check=True)


if __name__ == "__main__":
    main()
