#!/usr/bin/env python3
"""Compile the bindings generator, `jaibindgen`, which jacket runs to write a recipe's declarations.

    python3 tools/bindings/build_generator.py --jaic target/debug/jaic --out DIR
    python3 tools/bindings/build_generator.py --jaic DIR/jaic --out DIR --release

It needs a C compiler (and, on Windows, LLVM: docs/maintainers/tools/llvm-setup.md). The program links no
libclang: its helper library finds and loads the machine's when it first reads a header. `--release` makes it one
that can move, finding that helper beside itself; on Linux that needs `patchelf`. Docs: docs/tools/recipes.md.
"""

import argparse
import os
import platform
import re
import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from native_libs.build_native_libs import output_dir as native_libs
from toolkit.host import exe_name, require_tool
from toolkit.repo import ROOT
from toolkit import static_runtime

CHECKS = ROOT / "tools/developer_checks"


def run(command: list, env: dict | None = None) -> str:
    done = subprocess.run([str(part) for part in command], capture_output=True, text=True, encoding="utf-8",
                          errors="replace", cwd=ROOT, env=env)
    if done.returncode:
        raise SystemExit(f"`{' '.join(str(part) for part in command)}` exited {done.returncode}\n"
                         f"{done.stdout}{done.stderr}")
    return done.stdout


def rpaths(load_commands: str) -> list[str]:
    """The run paths `otool -l` lists.

    >>> rpaths("Load command 9\\n      cmd LC_RPATH\\n  cmdsize 48\\n     path /a/b (offset 12)\\n")
    ['/a/b']
    """
    return re.findall(r"cmd LC_RPATH\n\s*cmdsize \d+\n\s*path (.*) \(offset \d+\)", load_commands)


def linked(load_commands: str) -> str:
    """The libraries `otool -L` lists, one a line.

    >>> linked("jaibindgen:\\n\\t@rpath/libgenerator_platform.dylib (compatibility version 0.0.0, current version 0.0.0)\\n")
    '@rpath/libgenerator_platform.dylib'
    """
    return "\n".join(re.findall(r"^\s+(\S+) \(compatibility", load_commands, re.M))


def renames(needed: str, helper: str) -> dict[str, str]:
    """For the libraries a generator needs, the name to load instead: the helper library by name alone, where
    the linker recorded the path it was built at.

    >>> renames("/b/libgenerator_platform.so\\nlibc.so.6\\n", "libgenerator_platform.so")
    {'/b/libgenerator_platform.so': 'libgenerator_platform.so'}
    >>> renames("@rpath/libgenerator_platform.dylib\\n", "libgenerator_platform.dylib")
    {}
    """
    return {name: helper for name in needed.split() if name.endswith("/" + helper) and not name.startswith("@")}


def relocate(generator: Path, helper: Path) -> None:
    """Makes `generator` load `helper` from its own folder."""
    beside = generator.parent / helper.name
    if helper.resolve() != beside.resolve():
        shutil.copy2(helper, beside)
    if platform.system() == "Darwin":
        for path in rpaths(run(["otool", "-l", generator])):
            run(["install_name_tool", "-delete_rpath", path, generator])
        for name, wanted in renames(linked(run(["otool", "-L", generator])), helper.name).items():
            # A Mac loads a bare name from the working folder only: the helper goes through the run path.
            run(["install_name_tool", "-change", name, "@rpath/" + wanted, generator])
        run(["install_name_tool", "-add_rpath", "@executable_path", generator])
        run(["codesign", "--force", "-s", "-", generator])
    elif platform.system() == "Linux":
        patchelf = require_tool("patchelf", "install the distribution's `patchelf`")
        for name, wanted in renames(run([patchelf, "--print-needed", generator]), helper.name).items():
            run([patchelf, "--replace-needed", name, wanted, generator])
        run([patchelf, "--set-rpath", "$ORIGIN", generator])


def build(jaic: Path, out: Path, release: bool = False) -> Path:
    """The generator compiled by `jaic` into `out`."""
    out = out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    generator = out / exe_name("jaibindgen")
    environment = None
    if platform.system() == "Windows":
        cpu = "arm64" if platform.machine().lower() == "arm64" else "x64"
        libraries = native_libs(f"windows-{cpu}")
        prefix = os.environ.get("LLVM_PREFIX")
        if not prefix:
            raise SystemExit("set LLVM_PREFIX to the folder of an LLVM install")
        run([sys.executable, ROOT / "tools/ci/package_bindings_helpers.py", "--platform", f"windows-{cpu}",
             "--llvm-prefix", prefix, "--out", libraries])
        shutil.copy2(libraries / "generator_platform.dll", out / "generator_platform.dll")
    else:
        run([sys.executable, CHECKS / "build_generator_platform.py"])
        # The helper just built is in the checkout's stdlib, whichever jaic compiles.
        environment = {**os.environ, "JAIC_STDLIB": str(ROOT / "stdlib")}
    runtime = static_runtime.arguments() if release else []
    run([jaic, ROOT / "tools/bindings/generator/jaibindgen.jai", "-O2", "-no_debug_info", *runtime, "-exe",
         generator], env=environment)
    if platform.system() != "Windows" and (release or platform.system() == "Darwin"):
        suffix = "dylib" if platform.system() == "Darwin" else "so"
        relocate(generator, ROOT / f"stdlib/internal/developer-tools/libgenerator_platform.{suffix}")
    return generator


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--jaic", type=Path, required=True, help="the jaic that compiles it")
    parser.add_argument("--out", type=Path, required=True, help="the folder it goes into")
    parser.add_argument("--release", action="store_true", help="make it one that can be moved and shipped")
    args = parser.parse_args()
    print(build(args.jaic.resolve(), args.out, args.release))
    return 0


if __name__ == "__main__":
    sys.exit(main())
