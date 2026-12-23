#!/usr/bin/env python3
"""Execute public generator value printers and generated typed Jai values."""
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from developer_checks.dev_common import JAIC, JAIFMT, ROOT, labeled_runner, cargo_binary, output_dir



run = labeled_runner("Value emission")


def main():
    emitter = ROOT / "stdlib/Bindings_Generator/tests/driven/bindings-value-emission.jai"
    errors = ROOT / "stdlib/Bindings_Generator/tests/driven/bindings-value-emission-errors.jai"
    consumer = ROOT / "stdlib/Bindings_Generator/tests/driven/bindings-value-emission-roundtrip.jai"
    generated = output_dir("developer-tools-value-emission-generated.jai")
    for mode in ["interp", "0", "2"]:
        for source in [emitter, errors]:
            if mode == "interp":
                run([JAIC, source, "-interp"], "ok\n")
            else:
                executable = output_dir(f"developer-tools-{source.stem}-o{mode}")
                run([JAIC, source, f"-O{mode}", "-exe", executable])
                run([executable], "ok\n")
        run([JAIFMT, "--config", ROOT / "jacket.toml", generated])
        run([JAIC, consumer, "-interp", "-I", output_dir()], "ok\n")
        for optimization in [0, 2]:
            executable = output_dir(f"developer-tools-value-consumer-{mode}-o{optimization}")
            run([JAIC, consumer, f"-O{optimization}", "-exe", executable, "-I", output_dir()])
            run([executable], "ok\n")
    paths = [emitter, errors, consumer, generated, ROOT / "stdlib/Bindings_Generator/module.jai",
             ROOT / "stdlib/internal/developer-tools/binding-value-emission.jai",
             ROOT / "stdlib/internal/developer-tools/binding-type-emission.jai",
             ROOT / "stdlib/internal/developer-tools/binding-literals.jai"]
    run([JAIFMT, "--config", ROOT / "jacket.toml", "--check", *paths])
    # Driven programs are excluded from linting (jacket.toml); they are format-checked above and built by this check.
    run([cargo_binary("jailint"), "-D", "warnings", "-I", output_dir(), *paths[3:]])
    print("Seven public generator value/expression helpers and generated integer/float/string/enum/operator effects passed interpreter/native Mac O0/O2, formatting and strict lint")


if __name__ == "__main__":
    main()
