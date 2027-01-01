#!/usr/bin/env python3
"""Compare the generated libclang layouts and enum values with the official public C headers.

Only installed clang-c public headers supply the native cross-check. Generated probes
are durable products of this source under our own target directory.
"""
import json
import ctypes
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from developer_checks import build_developer_bindings
import re
from developer_checks.dev_common import JAIFMT, ROOT, labeled_runner, sha256_file, output_dir


run = labeled_runner('Native ABI probe', expected=None, env=None, timeout=60, stdout=True)


# The generator's libclang bindings (tools/bindings/generator/generate.py).
DECLARATIONS = [ROOT / "stdlib/internal/bindings/clang-c" / name for name in ("declarations.jai", "declarations-public.jai")]


def main():
    prefix = build_developer_bindings.llvm_prefix()
    declarations = "\n".join(path.read_text(encoding="utf-8") for path in DECLARATIONS)
    shapes = {}
    # A declaration that differs between targets is written once per `#if` branch, indented; each reading lists the
    # same members.
    pattern = r"^( *)(?:using )?(\w+) :: (struct|enum_flags|enum)\b[^{\n]*\{(\}|.*?^\1\})"
    for _, name, kind, body in re.findall(pattern, declarations, re.MULTILINE | re.DOTALL):
        # A record shows the C bit fields behind its `__bitfield` members in a block comment.
        shapes[name] = (kind, re.sub(r"(?ms)^ */\*$.*?^ *\*/$", "", body[:-1]))
    header_paths = sorted((prefix / "include/clang-c").glob("*.h"))
    headers = "\n".join(path.read_text(encoding="utf-8") for path in header_paths)
    public_c = re.sub(r"/\*.*?\*/|//[^\n]*", "", headers, flags=re.DOTALL)
    native_enums = dict(re.findall(r"\benum\s+(\w+)\s*\{(.*?)\}", public_c, re.DOTALL))
    anonymous_enums = {name: body for body, name in re.findall(r"typedef\s+enum\s*\{(.*?)\}\s*(\w+)\s*;", public_c, re.DOTALL)}
    native_enums.update(anonymous_enums)
    typedef_names = set(re.findall(r"\}\s*(\w+)\s*;", public_c)) | set(re.findall(r"\btypedef\s[^;{}]*?\b(\w+)\s*;", public_c))
    expressions = []
    for name, (kind, shape) in sorted(shapes.items()):
        if kind == "struct" and not shape.strip():
            continue  # Publicly opaque pointees have no native by-value layout.
        if kind == "struct":
            native_name = name if name in typedef_names else f"struct {name}"
        else:
            native_name = name if name in anonymous_enums else f"enum {name}"
        expressions.append((f"sizeof({native_name})", f"size_of(B.{name})"))
        expressions.append((f"_Alignof({native_name})", f"align_of(B.{name})"))
        if kind == "struct":
            for field in re.findall(r"^\s+(\w+)\s*:", shape, re.MULTILINE):
                if field.startswith("__bitfield"):
                    continue  # Named Jai storage for C bit fields; bindings-clang-options covers it.
                # The generator writes `_` before C names that are Jai keywords.
                native_field = "context" if field == "_context" else field
                expressions.append((f"offsetof({native_name}, {native_field})", f'offset_of(B.{name}, "{field}")'))
        else:
            if name not in native_enums:
                raise RuntimeError(f"Native public enum definition unavailable: {name}")
            # Obtain declarations independently of their initializer expressions.
            constants = set(re.findall(r"(?:^|,)\s*([A-Za-z_]\w*)\s*(?==|,|$)", native_enums[name]))
            # Each member is followed by its C name as a second name for it: `Success :: 0; CXError_Success :: Success;`.
            for native_name, member in re.findall(r"^\s+(\w+) :: ([A-Za-z_]\w*);", shape, re.MULTILINE):
                if native_name not in constants:
                    raise RuntimeError(f"Native enum constant unknown: {name}.{member}: {native_name}")
                expressions.append((native_name, f"cast(s64) B.{name}.{member}"))
    source = ['#include <clang-c/Index.h>', '#include <clang-c/BuildSystem.h>', '#include <stddef.h>', '#include <stdio.h>', 'int main(void) {']
    for expression, _ in expressions:
        source.append(f'    printf("%lld\\n", (long long) ({expression}));')
    source.append('    return 0;\n}')
    c_path = output_dir("developer-tools-native-abi.c")
    c_path.write_text("\n".join(source) + "\n", encoding="utf-8")
    executable = output_dir("developer-tools-native-abi")
    run([prefix / "bin/clang", "-std=c11", "-Wall", "-Wextra", "-Werror", "-I", prefix / "include", c_path, "-o", executable])
    values = run([executable]).splitlines()
    if len(values) != len(expressions):
        raise RuntimeError("Native ABI probe did not return every requested value")
    # This program checks the module's private declarations from outside the module's folder.
    jai = ['// jailint: allow-file(module-private-name)', '#import "Basic";', 'B :: #import "Bindings_Generator";', 'main :: () {']
    for (_, expression), value in zip(expressions, values):
        jai.append(f'    assert(({expression}) == {int(value)});')
    jai += ['    print("ok\\n");', '}']
    jai_path = output_dir("developer-tools-native-abi.jai")
    jai_path.write_text("\n".join(jai) + "\n", encoding="utf-8")
    run([JAIFMT, "--config", ROOT / "jacket.toml", jai_path])
    library_path = prefix / ("bin/libclang.dll" if sys.platform == "win32" else
                             "lib/libclang.dylib" if sys.platform == "darwin" else "lib/libclang.so")
    library = ctypes.CDLL(str(library_path))
    exports = set()
    exports.update(re.findall(r"^ *(clang_\w+) ::.*#foreign libclang;", declarations, re.MULTILINE))
    missing = []
    for name in sorted(exports):
        try:
            getattr(library, name)
        except AttributeError:
            missing.append(name)
    if missing:
        raise RuntimeError(f"Reviewed native bindings absent from installed official SDK: {missing}")
    evidence = {"scope": "host official SDK layouts and enum values; opaque pointees and direct procedure invocation excluded",
                "assertions": len(expressions), "sdk_prefix": str(prefix),
                "sdk_headers_sha256": {str(path): sha256_file(path) for path in header_paths},
                "compiler_version": run([prefix / "bin/clang", "--version"]),
                "probe_generator_sha256": sha256_file(Path(__file__)),
                "public_symbol_lookups": len(exports), "missing_public_symbols": missing,
                "native_expressions": [{"c": c, "jai": j, "value": int(value)} for (c, j), value in zip(expressions, values)]}
    (output_dir("developer-tools-native-abi-evidence.json")).write_text(json.dumps(evidence, indent=2) + "\n", encoding="utf-8")
    print(f"Native SDK cross-check prepared {len(expressions)} layout/enum comparisons; {len(exports)} public symbols resolve (not invoked)")


if __name__ == "__main__":
    main()
