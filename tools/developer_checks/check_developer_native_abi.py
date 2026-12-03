#!/usr/bin/env python3
"""Compare the native model layouts and enum values in Bindings_Generator with official public C headers.

Only installed clang-c public headers supply the native cross-check. Generated probes
are durable products of this source under our own target directory.
"""
import json
import ctypes
from developer_checks import build_developer_bindings
from pathlib import Path
import re
import sys
from developer_checks.dev_common import JAIFMT, ROOT, labeled_runner, sha256_file, output_dir


MODEL_FILES = ("native-model.jai", "native-parser-model.jai")


def block_end(text, open_index):
    """The index just past the brace that closes the one at `open_index`."""
    depth = 0
    for index in range(open_index, len(text)):
        if text[index] == "{":
            depth += 1
        elif text[index] == "}":
            depth -= 1
            if depth == 0:
                return index + 1
    raise ValueError("unbalanced braces in the native model")


def unix_text(text):
    """`text` with each `#if OS == .WINDOWS { A } else { B }` replaced by B."""
    marker = "#if OS == .WINDOWS {"
    while marker in text:
        start = text.index(marker)
        windows_end = block_end(text, start + len(marker) - 1)
        rest = text[windows_end:]
        if not rest.lstrip().startswith("else {"):
            text = text[:start] + rest
            continue
        else_open = windows_end + rest.index("{")
        else_end = block_end(text, else_open)
        text = text[:start] + text[else_open + 1 : else_end - 1] + text[else_end:]
    return text


def unix_declarations():
    """{name: (kind, body)} for each struct and enum the native model declares on Unix, where `kind` is
    `struct` or `enum` and `body` is the text between its braces."""
    result = {}
    for file in MODEL_FILES:
        text = unix_text((ROOT / "stdlib/Bindings_Generator" / file).read_text())
        for match in re.finditer(r"^\s*(\w+) :: (struct|enum)\b[^{\n]*\{", text, re.MULTILINE):
            end = block_end(text, match.end() - 1)
            result[match[1]] = (match[2], text[match.end() : end - 1])
    return result


run = labeled_runner('Native ABI probe', expected=None, env=None, timeout=60, stdout=True)


def main():
    prefix = build_developer_bindings.llvm_prefix()
    declarations = unix_declarations()
    header_paths = sorted((prefix / "include/clang-c").glob("*.h"))
    headers = "\n".join(path.read_text() for path in header_paths)
    public_c = re.sub(r"/\*.*?\*/|//[^\n]*", "", headers, flags=re.DOTALL)
    native_enums = dict(re.findall(r"\benum\s+(\w+)\s*\{(.*?)\}", public_c, re.DOTALL))
    anonymous_enums = {name: body for body, name in re.findall(r"typedef\s+enum\s*\{(.*?)\}\s*(\w+)\s*;", public_c, re.DOTALL)}
    native_enums.update(anonymous_enums)
    expressions = []
    for name, (kind, shape) in sorted(declarations.items()):
        if kind == "struct" and not shape.strip():
            continue  # Publicly opaque pointees have no native by-value layout.
        native_name = f"enum {name}" if kind == "enum" and name not in anonymous_enums else name
        if name == "CXUnsavedFile":
            native_name = "struct CXUnsavedFile"  # Public C tag has no typedef.
        expressions.append((f"sizeof({native_name})", f"size_of(B.{name})"))
        expressions.append((f"_Alignof({native_name})", f"align_of(B.{name})"))
        if kind == "struct":
            for field in re.findall(r"^\s+(\w+)\s*:(?!:)", shape, re.MULTILINE):
                if name == "CXIndexOptions" and field == "__bitfield":
                    continue  # Named Jai storage for C bit views; dedicated effect probe covers it.
                native_field = "context" if name == "CXCursorAndRangeVisitor" and field == "_context" else field
                expressions.append((f"offsetof({native_name}, {native_field})", f'offset_of(B.{name}, "{field}")'))
        else:
            if name not in native_enums:
                raise RuntimeError(f"Native public enum definition unavailable: {name}")
            # Obtain declarations independently of their initializer expressions.
            constants = re.findall(r"(?:^|,)\s*([A-Za-z_]\w*)\s*(?==|,|$)", native_enums[name])
            for member in re.findall(r"^\s+(\w+)\s*::", shape, re.MULTILINE):
                candidates = [value for value in constants if value == member or value.endswith("_" + member)]
                if len(candidates) != 1:
                    raise RuntimeError(f"Cannot uniquely match model/native enum member: {name}.{member}: {candidates}")
                expressions.append((candidates[0], f"cast(s64) B.{name}.{member}"))
    source = ['#include <clang-c/Index.h>', '#include <clang-c/BuildSystem.h>', '#include <stddef.h>', '#include <stdio.h>', 'int main(void) {']
    for expression, _ in expressions:
        source.append(f'    printf("%lld\\n", (long long) ({expression}));')
    source.append('    return 0;\n}')
    c_path = output_dir("developer-tools-native-abi.c")
    c_path.write_text("\n".join(source) + "\n")
    executable = output_dir("developer-tools-native-abi")
    run([prefix / "bin/clang", "-std=c11", "-Wall", "-Wextra", "-Werror", "-I", prefix / "include", c_path, "-o", executable])
    values = run([executable]).splitlines()
    if len(values) != len(expressions):
        raise RuntimeError("Native ABI probe did not return every requested value")
    jai = ['#import "Basic";', 'B :: #import "Bindings_Generator";', 'main :: () {']
    for (_, expression), value in zip(expressions, values):
        jai.append(f'    assert(({expression}) == {int(value)});')
    jai += ['    print("ok\\n");', '}']
    jai_path = output_dir("developer-tools-native-abi.jai")
    jai_path.write_text("\n".join(jai) + "\n")
    run([JAIFMT, "--config", ROOT / "jacket.toml", jai_path])
    library_path = prefix / ("bin/libclang.dll" if sys.platform == "win32" else
                             "lib/libclang.dylib" if sys.platform == "darwin" else "lib/libclang.so")
    library = ctypes.CDLL(str(library_path))
    exports = set()
    for path in [ROOT / "stdlib/Bindings_Generator/native-parser-api.jai", ROOT / "stdlib/Bindings_Generator/native-extended-api.jai"]:
        exports.update(re.findall(r"^\s*(clang_\w+)\s*::", path.read_text(), re.MULTILINE))
    missing = []
    for name in sorted(exports):
        try:
            getattr(library, name)
        except AttributeError:
            missing.append(name)
    if missing:
        raise RuntimeError(f"Native bindings absent from installed official SDK: {missing}")
    evidence = {"scope": "host official SDK layouts and enum values; opaque pointees and direct procedure invocation excluded",
                "assertions": len(expressions), "sdk_prefix": str(prefix),
                "sdk_headers_sha256": {str(path): sha256_file(path) for path in header_paths},
                "compiler_version": run([prefix / "bin/clang", "--version"]),
                "probe_generator_sha256": sha256_file(Path(__file__)),
                "public_symbol_lookups": len(exports), "missing_public_symbols": missing,
                "native_expressions": [{"c": c, "jai": j, "value": int(value)} for (c, j), value in zip(expressions, values)]}
    (output_dir("developer-tools-native-abi-evidence.json")).write_text(json.dumps(evidence, indent=2) + "\n")
    print(f"Native SDK cross-check prepared {len(expressions)} layout/enum comparisons; {len(exports)} public symbols resolve (not invoked)")


if __name__ == "__main__":
    main()
