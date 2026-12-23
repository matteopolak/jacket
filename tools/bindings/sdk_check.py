"""Checks the declarations of a library of Apple's systems against the headers of the installed SDK.

`recipe_tests.py` uses it on a Mac for a recipe that has `recipes/tests/<name>.sdk.mm`, which imports the library's own
headers and may hold assertions of its own. Two things are checked for each target:

- `different_from_sdk`: the headers a recipe reads in place of the SDK's (`system-headers`) give the declarations that
  the SDK's own give.
- `check_records`: every size, alignment and member offset the declarations assert is the one the library's own C
  header gives. A record that the installed SDK does not declare yet, or names without its members, is named, not checked.
"""

from __future__ import annotations

import difflib
import re
import subprocess
from pathlib import Path

ASSERT = re.compile(r'^#assert\((size_of|align_of|offset_of)\((\w+)(?:, "([\w.]+)")?\) == (\d+)\);$', re.MULTILINE)
VERSION_MACRO = re.compile(r"^#define (__(?:MAC|IPHONE)_\d+_\d+) (\d+)$", re.MULTILINE)
UNKNOWN = re.compile(r"use of undeclared identifier '(\w+)'|unknown type name '(\w+)'")


def sdk_of(target: str) -> str:
    """The SDK that `xcrun` has for `target`.

    >>> sdk_of("aarch64-apple-macosx11.0"), sdk_of("arm64-apple-ios16.0"), sdk_of("x86_64-apple-ios-simulator")
    ('macosx', 'iphoneos', 'iphonesimulator')
    """
    if "-ios" not in target:
        return "macosx"
    return "iphonesimulator" if target.endswith("simulator") else "iphoneos"


def clang_target(target: str) -> str:
    """`target` with the system version that Clang needs to know the SDK's declarations.

    >>> clang_target("x86_64-apple-ios-simulator"), clang_target("aarch64-apple-macosx11.0")
    ('x86_64-apple-ios16.0-simulator', 'arm64-apple-macosx11.0')
    """
    return target.replace("aarch64", "arm64").replace("-ios-", "-ios16.0-")


def with_sdk_headers(recipe: str, stand_in: str) -> str:
    """The text of a recipe without its `system-headers`, so the generator reads the SDK's. `stand_in` is the text of the
    header they name. The system versions it defines are defined for the SDK too: one that is older than the library's
    headers lacks them, and the headers would read it as another system. A newer SDK defines the same numbers.

    >>> text = '[bindings]\\ndefines = ["A"]\\n[bindings.system-headers]\\nfile = "x.h"\\nnames = [\\n    "y.h",\\n]\\n\\n[[when]]\\nb = 2\\n'
    >>> with_sdk_headers(text, "#define __MAC_26_0 260000\\n#define B 1\\n")
    '[bindings]\\ndefines = ["A", "__MAC_26_0=260000"]\\n[[when]]\\nb = 2\\n'
    """
    recipe = re.sub(r"^\[bindings\.system-headers\]\n.*?(?=^\[|\Z)", "", recipe, flags=re.MULTILINE | re.DOTALL)
    versions = "".join(f', "{name}={value}"' for name, value in VERSION_MACRO.findall(stand_in))
    cut, found = re.subn(r'^(defines = \[[^\]]*")(,?\s*\])', lambda m: m[1] + versions + m[2], recipe, count=1, flags=re.MULTILINE)
    if versions and not found:
        raise ValueError("the recipe has no `defines` to add the SDK's system versions to")
    return cut


def records(declarations: str) -> list[str]:
    """The records the declarations assert the layout of.

    >>> records('#assert(size_of(A) == 8);\\n#assert(offset_of(A, "x") == 0);\\n#assert(size_of(B) == 4);\\n')
    ['A', 'B']
    """
    return list(dict.fromkeys(found[2] for found in ASSERT.finditer(declarations)))


def c_asserts(declarations: str, absent: set[str]) -> str:
    """The layout assertions of the declarations in C++, except those of the records in `absent`.

    >>> print(c_asserts('#assert(align_of(A) == 8);\\n#assert(offset_of(A, "x") == 4);\\n#assert(size_of(B) == 4);\\n', {"B"}))
    static_assert(alignof(A) == 8, "align_of(A)");
    static_assert(offsetof(A, x) == 4, "offset_of(A, x)");
    """
    lines = []
    for kind, record, member, value in ASSERT.findall(declarations):
        if record not in absent:
            named = f"{record}, {member}" if member else record
            function = {"size_of": "sizeof", "align_of": "alignof", "offset_of": "offsetof"}[kind]
            lines.append(f'static_assert({function}({named}) == {value}, "{kind}({named})");')
    return "\n".join(lines)


def unknown_names(errors: str) -> set[str]:
    """The names that Clang's errors say are not declared.

    >>> sorted(unknown_names("a.mm:3:1: error: use of undeclared identifier 'B'\\na.mm:4:1: error: unknown type name 'C'"))
    ['B', 'C']
    """
    return {first or second for first, second in UNKNOWN.findall(errors)}


def open_names(errors: str) -> set[str]:
    """The records that Clang's errors say are named without their members, so they have no layout.

    >>> open_names("a.mm:3:1: error: invalid application of 'sizeof' to an incomplete type 'B'")
    {'B'}
    """
    return set(re.findall(r"error: invalid application of 'sizeof' to an incomplete type '(?:struct )?(\w+)'", errors))


def compile_source(source: Path, target: str) -> str:
    """The errors Clang has for `source` with the SDK of `target`; empty when it has none."""
    done = subprocess.run(
        ["xcrun", "--sdk", sdk_of(target), "clang++", "-target", clang_target(target), "-std=c++20", "-fsyntax-only",
         "-w", "-ferror-limit=0", str(source)],
        capture_output=True, text=True, encoding="utf-8", errors="replace", check=False)
    return done.stderr if done.returncode else ""


def check_records(headers: Path, declarations: str, target: str, work: Path, compiled=compile_source) -> str:
    """Asserts the layouts in `declarations` against the C headers that `headers` imports; returns what was checked.
    Raises `ValueError` with Clang's errors when one differs."""
    names = records(declarations)
    source = work / "layouts.mm"
    # A path, so what `headers` includes beside it is found.
    imported = f'#include "{headers.resolve().as_posix()}"\n'
    source.write_text(imported + "".join(f"static_assert(sizeof({name}) > 0);\n" for name in names), encoding="utf-8")
    errors = compiled(source, target)
    absent = unknown_names(errors) & set(names)
    without_layout = open_names(errors) & set(names)
    source.write_text(imported + c_asserts(declarations, absent | without_layout) + "\n", encoding="utf-8")
    errors = compiled(source, target)
    if errors:
        raise ValueError(f"the records differ from the SDK's for {target}:\n{errors}")
    checked = len(names) - len(absent | without_layout)
    if not checked:
        raise ValueError(f"the SDK for {target} gives the layout of none of the records {', '.join(names)}")
    said = f"{target}: {checked} records are laid out as in the SDK"
    if absent:
        said += f", which lacks {', '.join(sorted(absent))}"
    if without_layout:
        said += f"; it names {', '.join(sorted(without_layout))} without members"
    return said


def different_from_sdk(stand_in: str, sdk: str) -> str:
    """The difference of the declarations read with the recipe's own headers and with the SDK's, or an empty string."""
    return "\n".join(difflib.unified_diff(stand_in.splitlines(), sdk.splitlines(), "system-headers", "SDK", lineterm="", n=1))
