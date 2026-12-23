#!/usr/bin/env python3
"""Targeted original C++ customization and C-model regression effects on the host."""

import platform
import subprocess
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from developer_checks import build_developer_bindings
from developer_checks import build_generator_platform
from developer_checks.driven_sources import driven
from developer_checks.dev_common import ENV, JAIC, JAIFMT, ROOT, labeled_runner, cargo_binary, output_dir



run = labeled_runner('Targeted C++ workflow')


def prepare_callback_input(prefix, flags, suffix):
    """A real C pointer parameter for the ordinary Jai wrapper callback control."""
    target = output_dir()
    (target / "developer-tools-cpp-callback.h").write_text(
        "int original_callback_value(const int *value);\n", encoding="utf-8"
    )
    source = target / "developer-tools-cpp-callback.c"
    source.write_text(
        '#include "developer-tools-cpp-callback.h"\n'
        "int original_callback_value(const int *value) { return *value * 10 + 3; }\n", encoding="utf-8"
    )
    run(
        [
            prefix / "bin/clang",
            "-std=c11",
            "-O2",
            "-Wall",
            "-Wextra",
            "-Werror",
            *flags,
            source,
            "-o",
            target / f"libdeveloper_tools_cpp_callback.{suffix}",
        ]
    )


def reject_wrong_adapter_schema(consumer):
    """Keep the original aggregate ABI mismatch as a source-only negative."""
    original = consumer.read_text(encoding="utf-8")
    import_line = 'G :: #import "developer-tools-cpp-custom-bridge";'
    if original.count(import_line) != 1:
        raise RuntimeError("Required bridge consumer import is missing or ambiguous")
    negative = output_dir("developer-tools-cpp-wrong-abi.jai")
    negative.write_text(
        original.replace(
            import_line, 'G :: #import "developer-tools-cpp-custom-generated";'
        ), encoding="utf-8"
    )
    result = subprocess.run(
        [str(JAIC), str(negative), "-check", "-I", str(output_dir())],
        cwd=ROOT,
        env=ENV,
        text=True,
        capture_output=True,
        timeout=90, encoding="utf-8",
    )
    if (
        result.returncode == 0
        or "make_custom_record" not in result.stderr
        or "parameter `value` given twice" not in result.stderr
    ):
        raise RuntimeError(
            f"Wrong adapter schema did not produce its required ABI rejection: {result.stderr}"
        )


def check_cpp_custom():
    prefix = build_developer_bindings.llvm_prefix()
    # The public generator executes this real host provider on every native OS.
    # Its preparation must not depend on the Darwin-only object cross-check suite.
    build_generator_platform.build(prefix)
    emitter = ROOT / "stdlib/Bindings_Generator/tests/driven/bindings-cpp-custom.jai"
    consumer = ROOT / "stdlib/Bindings_Generator/tests/driven/bindings-cpp-custom-roundtrip.jai"
    generated_schemas = [
        output_dir(f"developer-tools-cpp-{name}.jai")
        for name in ["custom-generated", "custom-bridge", "callback-generated"]
    ]
    flags = build_developer_bindings.shared_flags()
    suffix = "dylib" if platform.system() == "Darwin" else "so"
    prepare_callback_input(prefix, flags, suffix)
    # The generator must inspect the real C++ exports before an adapter exists.
    # Build the original input first; the bridge build below replaces it only
    # after generation has completed in its separate process.
    run(
        [
            prefix / "bin/clang++",
            "-std=c++17",
            "-O2",
            "-Wall",
            "-Wextra",
            "-Werror",
            *flags,
            ROOT / "stdlib/Bindings_Generator/tests/driven/bindings-cpp-custom-native.cpp",
            "-o",
            output_dir(f"libdeveloper_tools_cpp_custom.{suffix}"),
        ]
    )
    for name, source in [
        ("bindings", "input"),
        ("properties", "model-properties"),
        ("macros", "macro-values"),
        ("merge", "macro-merge"),
    ]:
        run(
            [
                prefix / "bin/clang",
                "-std=c11",
                "-O2",
                "-Wall",
                "-Wextra",
                "-Werror",
                *flags,
                driven(f"bindings-{source}.c"),
                "-o",
                output_dir(f"libdeveloper_tools_{name}.{suffix}"),
            ]
        )
    for mode in ["interp", "0", "2"]:
        if mode == "interp":
            run([JAIC, emitter, "-interp"], "ok\n")
        else:
            executable = output_dir(f"developer-tools-cpp-custom-emitter-o{mode}")
            run([JAIC, emitter, f"-O{mode}", "-exe", executable])
            run([executable], "ok\n")
        for generated in generated_schemas:
            run([JAIFMT, "--config", ROOT / "jacket.toml", generated])
            run(
                [
                    JAIFMT,
                    "--config",
                    ROOT / "jacket.toml",
                    "--check",
                    generated,
                ]
            )
            run([cargo_binary("jailint"), "-D", "warnings", generated])
        reject_wrong_adapter_schema(consumer)
        for optimization in [0, 2]:
            run(
                [
                    prefix / "bin/clang++",
                    "-std=c++17",
                    f"-O{optimization}",
                    "-Wall",
                    "-Wextra",
                    "-Werror",
                    *flags,
                    output_dir("developer-tools-cpp-custom.cpp"),
                    ROOT / "stdlib/Bindings_Generator/tests/driven/bindings-cpp-custom-native.cpp",
                    "-o",
                    output_dir(f"libdeveloper_tools_cpp_custom.{suffix}"),
                ]
            )
            run([JAIC, consumer, "-interp", "-I", output_dir()], "ok\n")
            executable = output_dir(
                f"developer-tools-cpp-custom-consumer-{mode}-o{optimization}"
            )
            run(
                [
                    JAIC,
                    consumer,
                    f"-O{optimization}",
                    "-exe",
                    executable,
                    "-I",
                    output_dir(),
                ]
            )
            run([executable], "ok\n")
    print(
        "Customized C++ overload/POD/reference and real argument-wrapper callbacks passed interpreter/native host O0/O2",
        flush=True,
    )


def check_c_model_regressions():
    # Same model/parser changed: retain real C callback, macro and type effects.
    for name in [
        "bindings-custom",
        "bindings-model-properties",
        "bindings-macro-custom",
        "bindings-macro-enums",
        "bindings-macro-merge",
        "bindings-typedef-unwrap-subclass",
    ]:
        source = driven(f"{name}.jai")
        if not source.exists():
            raise RuntimeError(
                f"Required existing model regression fixture is absent: {source}"
            )
        run([JAIC, source, "-interp", "-I", output_dir()], "ok\n")
        for optimization in [0, 2]:
            executable = (
                output_dir(f"developer-tools-cpp-regression-{name}-o{optimization}")
            )
            run(
                [
                    JAIC,
                    source,
                    f"-O{optimization}",
                    "-exe",
                    executable,
                    "-I",
                    output_dir(),
                ]
            )
            run([executable], "ok\n")
    print(
        "Required C-model regressions passed interpreter/native host O0/O2",
        flush=True,
    )


def main():
    check_cpp_custom()
    check_c_model_regressions()


if __name__ == "__main__":
    main()
