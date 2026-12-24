#!/usr/bin/env python3
"""Generated wrappers for C++ functions that pass SIMD vectors by value, called in a built library."""
import os
import platform
import shutil

import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from developer_checks.dev_common import ENV, JAIC, labeled_runner
from developer_checks.driven_sources import driven
from repo_output import output_dir
from developer_checks import build_developer_bindings


def main():
    prefix = build_developer_bindings.llvm_prefix()
    work = output_dir("vector-values")
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True, exist_ok=True)
    flags = ["-dynamiclib"] if platform.system() == "Darwin" else ["-shared", "-fPIC"]
    suffix = "dylib" if platform.system() == "Darwin" else "so"
    library = work / f"libvectorvalues.{suffix}"
    # The generator searches the headers of the C compiler on PATH, which must be the libclang's own for the intrinsics.
    env = dict(ENV, PATH=os.pathsep.join([str(prefix / "bin"), ENV.get("PATH", os.environ["PATH"])]),
               JAIC_NATIVE_LIBS=os.pathsep.join(filter(None, [str(work), str(prefix / "lib"), ENV.get("JAIC_NATIVE_LIBS")])))
    run = labeled_runner("SIMD vector values", env=env, timeout=180)

    native = driven("bindings-vector-values.cpp")
    consumer = work / "roundtrip.jai"
    consumer.write_text(driven("bindings-vector-values-roundtrip.jai").read_text(encoding="utf-8"), encoding="utf-8")
    # The generator says what it wrote and what it left out; the program's own assertions are the check.
    run([JAIC, driven("bindings-vector-values.jai"), "-interp", "--", work, native.parent], None, stderr=None)

    for optimization in [0, 2]:
        run([prefix / "bin/clang++", "-std=c++17", "-Wall", "-Wextra", "-Werror", f"-O{optimization}", *flags,
             "-I", native.parent, native, work / "vector_values_inline.cpp", "-o", library])
        run([JAIC, consumer, "-interp", "-I", work], "ok\n")
        executable = work / f"roundtrip-o{optimization}"
        run([JAIC, consumer, f"-O{optimization}", "-I", work, "-exe", executable])
        run([executable], "ok\n")

    print("SIMD vectors passed by value reached free functions, methods, constructors and a virtual method of a "
          "C++ library (interpreter, native O0/O2)")


if __name__ == "__main__":
    main()
