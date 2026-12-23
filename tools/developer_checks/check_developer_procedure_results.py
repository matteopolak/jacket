#!/usr/bin/env python3
"""Generated functions that return procedures: parenthesized result, then real calls against C."""
import platform
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from developer_checks.dev_common import JAIFMT, ROOT, labeled_runner, cargo_binary, output_dir
from developer_checks.build_developer_bindings import llvm_prefix


run = labeled_runner('Procedure results')


def main():
    prefix = llvm_prefix()
    jaic = cargo_binary("jaic")
    driven = ROOT / "stdlib/Bindings_Generator/tests/driven"
    source = driven / "bindings-procedure-results.jai"
    consumer = driven / "bindings-procedure-results-roundtrip.jai"
    generated = output_dir("developer-tools-procedure-results-generated.jai")
    flags = ["-dynamiclib"] if platform.system() == "Darwin" else ["-shared", "-fPIC"]
    suffix = "dylib" if platform.system() == "Darwin" else "so"
    library = output_dir(f"libdeveloper_tools_procedure_results.{suffix}")

    def build_library(optimization):
        run([prefix / "bin/clang", "-std=c11", f"-O{optimization}", "-Wall", "-Wextra", "-Werror", *flags,
             driven / "bindings-procedure-results-native.c", "-o", library])

    # The generator reads the library's exported symbols, so it is built before generating.
    build_library(0)
    run([jaic, source, "-interp"], "ok\n")
    run([JAIFMT, "--config", ROOT / "jacket.toml", generated])
    for optimization in [0, 2]:
        build_library(optimization)
        run([jaic, consumer, "-interp", "-I", output_dir()], "ok\n")
        executable = output_dir(f"developer-tools-procedure-results-consumer-o{optimization}")
        run([jaic, consumer, f"-O{optimization}", "-exe", executable, "-I", output_dir()])
        run([executable], "ok\n")
    # Only the generated file is linted: the emitter alone does not compile, and the driven programs are excluded (jacket.toml).
    paths = [source, consumer, generated, ROOT / "stdlib/internal/developer-tools/binding-type-emission.jai"]
    run([JAIFMT, "--config", ROOT / "jacket.toml", "--check", *paths])
    run([cargo_binary("jailint"), "-D", "warnings", "-I", output_dir(), generated])
    print("Functions returning procedures print the result in parentheses and call through real C in the interpreter and native O0/O2")


if __name__ == "__main__":
    main()
