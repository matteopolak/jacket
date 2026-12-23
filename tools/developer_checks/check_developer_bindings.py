#!/usr/bin/env python3
"""Build and validate the private, staged libclang C binding pipeline."""
import json
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from developer_checks import build_developer_bindings
from developer_checks.driven_sources import driven
from developer_checks.dev_common import JAIFMT, ROOT, run_checked, sha256_file, cargo_binary, output_dir, TRIPLES


def run(command, expected="", returncode=0, diagnostic=None):
    result = run_checked(command, label="Bindings", expected=expected, code=returncode,
                         stderr="" if diagnostic is None else None, timeout=60)
    if diagnostic is not None and diagnostic not in result.stderr:
        raise RuntimeError(f"Missing diagnostic {diagnostic}: {result.stderr}")
    return result.stdout


def main():
    prefix = build_developer_bindings.llvm_prefix()
    tool = build_developer_bindings.build(prefix)
    source = ROOT / "stdlib/internal/developer-tools/clang-bindings/main.c"
    output = output_dir("developer-tools-generated.jai")
    header = ROOT / "stdlib/Bindings_Generator/tests/driven/bindings-input.h"
    run([tool, header, output, "developer_tools_bindings"])
    before = output.read_bytes()
    run([tool, header, output, "developer_tools_bindings"])
    if output.read_bytes() != before:
        raise RuntimeError("Binding generation is not deterministic")
    run([prefix / "bin/clang", "-std=c11", "-Wall", "-Wextra", "-Werror", *build_developer_bindings.shared_flags(),
         ROOT / "stdlib/Bindings_Generator/tests/driven/bindings-input.c", "-o", build_developer_bindings.shared_library("developer_tools_bindings")])
    jaic = cargo_binary("jaic")
    fixture = ROOT / "stdlib/Bindings_Generator/tests/driven/bindings-roundtrip.jai"
    run([jaic, fixture, "-interp", "-I", output_dir()], "ok\n")
    for optimization in [0, 2]:
        exe = output_dir(f"developer-tools-bindings-o{optimization}")
        run([jaic, fixture, f"-O{optimization}", "-exe", exe, "-I", output_dir()])
        run([exe], "ok\n")
    rejected = output_dir("developer-tools-rejected.jai")
    run([tool, ROOT / "stdlib/Bindings_Generator/tests/driven/bindings-macro.h", output, "native"])
    if "NUMERIC_MACRO :: cast(s32) 17;" not in output.read_text(encoding="utf-8"):
        raise RuntimeError("Original numeric macro must now generate an actual typed constant")
    for case, reason in [("bitfield", "bitfield member"), ("malformed", "error:"),
                         ("macro-function", "function-like macro"),
                         ("macro-wide-string", "not a supported byte string constant"),
                         ("macro-nul-string", "not a supported byte string constant")]:
        rejected.write_text("existing output must survive", encoding="utf-8")
        run([tool, driven(f"bindings-{case}.h"), rejected, "native"],
            returncode=1, diagnostic=reason)
        if rejected.read_text(encoding="utf-8") != "existing output must survive":
            raise RuntimeError(f"{case} replaced output despite generation failure")
    # Infinity and NaN are written as the bits of the float.
    run([tool, driven("bindings-macro-nonfinite.h"), output, "native"])
    if "ORIGINAL_INFINITY :: 0h7F800000;" not in output.read_text(encoding="utf-8"):
        raise RuntimeError("A non-finite floating macro must be written as the bits of its float")
    cpp_header = ROOT / "stdlib/Bindings_Generator/tests/driven/bindings-cpp-input.h"
    run([prefix / "bin/clang++", "-x", "c++", "-std=c++17", "-Wall", "-Wextra", "-Werror", "-fsyntax-only", cpp_header])
    for triple in ["aarch64-apple-macos", TRIPLES["linux-x64"], TRIPLES["windows-x64"]]:
        rejected.write_text("existing output must survive", encoding="utf-8")
        run([tool, cpp_header, rejected, "native", f"--target={triple}", "-x", "c++", "-std=c++17"],
            returncode=1, diagnostic="duplicate C bridge output name")
        if rejected.read_text(encoding="utf-8") != "existing output must survive":
            raise RuntimeError("Colliding C++ adapter names replaced the destination")
    for triple, os_name, spelling in [(TRIPLES["linux-x64"], "linux", "NativeLong :: s64;"),
                                      (TRIPLES["windows-x64"], "windows", "NativeLong :: s32;")]:
        run([tool, header, output, "developer_tools_bindings", f"--target={triple}"])
        if spelling not in output.read_text(encoding="utf-8"):
            raise RuntimeError(f"Target-dependent C long ABI was not preserved: {triple}")
        run([jaic, fixture, "-check", "-os", os_name, "-cpu", "x64", "-I", output_dir()])
    run([tool, header, output, "developer_tools_bindings"])
    run([JAIFMT, "--config", ROOT / "jacket.toml", output, fixture])
    run([JAIFMT, "--config", ROOT / "jacket.toml", "--check", output, fixture])
    run([cargo_binary("jailint"), "-D", "warnings", "-I", output_dir(), output, fixture])
    macro_header = ROOT / "stdlib/Bindings_Generator/tests/driven/bindings-macro-values.h"
    macro_output = output_dir("developer-tools-macros-generated.jai")
    macro_fixture = ROOT / "stdlib/Bindings_Generator/tests/driven/bindings-macros-roundtrip.jai"
    for triple, os_name, width in [(TRIPLES["linux-x64"], "linux", 8),
                                    (TRIPLES["windows-x64"], "windows", 4)]:
        run([tool, macro_header, macro_output, "developer_tools_macros", f"--target={triple}"])
        if f"ORIGINAL_LONG_BYTES :: cast(u64) {width};" not in macro_output.read_text(encoding="utf-8"):
            raise RuntimeError("Macro sizeof must use the requested target ABI")
        run([jaic, macro_fixture, "-check", "-os", os_name, "-cpu", "x64", "-I", output_dir()])
    run([tool, macro_header, macro_output, "developer_tools_macros"])
    run([tool, macro_header, macro_output, "developer_tools_macros", "-pedantic-errors", "-Wall", "-Wextra", "-Werror"])
    run([JAIFMT, "--config", ROOT / "jacket.toml", macro_output])
    run([JAIFMT, "--config", ROOT / "jacket.toml", "--check", macro_output])
    run([cargo_binary("jailint"), "-D", "warnings", "-I", output_dir(), macro_output])
    inputs = {str(path): sha256_file(path)
              for path in [prefix / "include/clang-c/Index.h", prefix / "include/clang-c/CXString.h",
                           prefix / "include/clang-c/BuildSystem.h"]}
    metadata = {"scope": "staged libclang backend used by the supported public Bindings_Generator facade; full compatibility remains pending",
                "sdk_headers_sha256": inputs, "clang_version": run([prefix / "bin/clang", "--version"], expected=None),
                "source_sha256": sha256_file(source),
                "tests": "interpreter/native O0/O2 call and mutation, callbacks, enum and record layout; rejection preserves output; Linux/Windows target-dependent long"}
    (output_dir("developer-tools-clang-evidence.json")).write_text(json.dumps(metadata, indent=2) + "\n", encoding="utf-8")
    print("Private libclang pipeline: C/Jai effects and callback round trips, rejection preservation, deterministic output and two target ABI checks passed")


if __name__ == "__main__":
    main()
