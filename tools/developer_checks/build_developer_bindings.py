#!/usr/bin/env python3
"""Build the independently authored binding tool beside its private stdlib sources.

Requires an official LLVM SDK containing clang-c headers and libclang. On Mac,
the runtime closure is staged beside the helper with relocatable load paths, unless
`--in-place` asks for a link to the SDK's libclang, for a build that copies none of it.
Generated native images are build artifacts, not vendored compatibility inputs.
Shared build integration is coordinator-owned.
"""
import argparse
import os
from pathlib import Path
import platform
import subprocess
import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from developer_checks import developer_native_runtime
from toolkit import llvm
from developer_checks.dev_common import ROOT, output_dir


def llvm_prefix(prefix=None):
    configured = prefix or os.environ.get("DEVELOPER_TOOLS_LLVM_PREFIX") or llvm.configured_prefix()
    if not configured:
        config = llvm.llvm_config()
        if not config:
            raise RuntimeError(f"set DEVELOPER_TOOLS_LLVM_PREFIX or {llvm.sys_prefix_var()} to the official LLVM SDK")
        # The folder holding the llvm-config found, when it is the SDK: a package manager's stable
        # link (Homebrew's opt/llvm) survives upgrades; the versioned folder `--prefix` reports doesn't.
        found = Path(config).absolute().parent.parent
        if (found / "include/clang-c/Index.h").is_file():
            configured = found
        else:
            configured = subprocess.check_output([str(config), "--prefix"], text=True, encoding="utf-8").strip()
    # Not resolved: the recorded tool paths must keep the link, not the folder it points at today.
    sdk = Path(configured).absolute()
    if not sdk.is_dir():
        raise RuntimeError(f"LLVM SDK folder not found: {sdk}")
    if not (sdk / "include/clang-c/Index.h").is_file():
        raise RuntimeError("official LLVM SDK lacks clang-c/Index.h: " + str(sdk))
    # An older libclang drops the doc comments of macros, so the generated bindings would silently differ.
    if not (sdk / "lib/clang" / llvm.major()).is_dir():
        raise RuntimeError(f"{sdk} is not LLVM {llvm.major()}, the version Bindings_Generator is pinned to "
                           "(docs/maintainers/tools/llvm-setup.md); point DEVELOPER_TOOLS_LLVM_PREFIX at an LLVM "
                           f"{llvm.major()} install")
    return sdk


def mingw_prefix():
    """The Homebrew MinGW-w64 x86-64 toolchain: DEVELOPER_TOOLS_MINGW_PREFIX, else the formula's
    own prefix (which differs between Apple silicon and Intel Homebrew)."""
    configured = os.environ.get("DEVELOPER_TOOLS_MINGW_PREFIX")
    if configured:
        return Path(configured)
    formula = subprocess.check_output(["brew", "--prefix", "mingw-w64"], text=True, encoding="utf-8").strip()
    return Path(formula) / "toolchain-x86_64"


def shared_flags():
    if platform.system() == "Darwin":
        return ["-dynamiclib"]
    if platform.system() == "Linux":
        return ["-shared", "-fPIC"]
    raise RuntimeError("developer-tool native verification requires a macOS/Linux SDK host")


def shared_library(name, directory=None):
    suffix = "dylib" if platform.system() == "Darwin" else "so"
    shared_flags()  # Diagnose unsupported hosts before choosing a filename.
    return (directory or output_dir()) / ("lib" + name + "." + suffix)


def build(prefix=None, in_place=False):
    if platform.system() not in {"Darwin", "Linux"}:
        raise RuntimeError("Binding tool build currently supports macOS/Linux hosts")
    prefix = llvm_prefix(prefix)
    directory = ROOT / "stdlib/internal/developer-tools/clang-bindings"
    output = directory / "developer-tools-clang"
    staged = platform.system() == "Darwin" and not in_place
    loader_flags = ["-Wl,-headerpad_max_install_names"] if staged else ["-Wl,-rpath," + str(prefix / "lib")]
    subprocess.run([str(prefix / "bin/clang"), "-std=c11", "-O2", "-Wall", "-Wextra", "-Werror",
                    "-I", str(prefix / "include"), str(directory / "main.c"), "-L", str(prefix / "lib"),
                    *loader_flags, "-lclang", "-o", str(output)],
                   cwd=ROOT, check=True)
    library_name = "libclang.dylib" if platform.system() == "Darwin" else "libclang.so"
    library = prefix / "lib" / library_name
    if not library.is_file():
        raise RuntimeError(f"Official SDK is missing {library_name}")
    if staged:
        names = [library_name, *developer_native_runtime.runtime_names(output)]
        developer_native_runtime.stage_macos_sdk(prefix, directory, list(dict.fromkeys(names)))
        developer_native_runtime.relocate_macos_helper(output, directory)
    else:
        link = directory / library_name
        if link.is_symlink():
            link.unlink()
        elif link.exists():
            raise RuntimeError(f"Refusing to replace non-symlink native dependency: {link}")
        link.symlink_to(library)
    (directory / "compiler-path.txt").write_text(str(prefix / "bin/clang"), encoding="utf-8")
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--llvm-prefix", type=Path)
    parser.add_argument("--in-place", action="store_true", help="link the SDK's libclang, copying nothing")
    args = parser.parse_args()
    print("Built private binding tool from source:", build(args.llvm_prefix, args.in_place).relative_to(ROOT))


if __name__ == "__main__":
    main()
