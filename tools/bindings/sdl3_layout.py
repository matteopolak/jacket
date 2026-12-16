"""The C compiler's check of the SDL3 bindings' record layouts, written from the bindings themselves.

`Bindings_Generator` writes a `#assert` for the size and alignment of every record it binds and the offset of each
member, from clang's layout for the system the headers were read for. `layout_header` turns those that apply to one
system into C `_Static_assert`s, so the compiler that builds the native library, on that system, checks what the
Jai compiler checks. Nothing is kept: the asserts are read from `stdlib/Extensions/SDL3/declarations.jai` whenever the
library is built (`sdl3_native.py`). Docs: docs/extensions/sdl3.md.
"""

import re
from pathlib import Path

from toolkit.repo import ROOT

DECLARATIONS = ROOT / "stdlib/Extensions/SDL3/declarations.jai"
NAMES = ROOT / "stdlib/Bindings_Generator/compatibility-names.jai"
OS_TAGS = {"macos": ".MACOS", "linux": ".LINUX", "windows": ".WINDOWS"}
ASSERT = re.compile(r'#assert\((size_of|align_of|offset_of)\((\w+)(?:, "(\w+)")?\) == (\d+)\);')


def reserved_names():
    """The names a generated binding writes with a `_` in front, read from the generator."""
    text = NAMES.read_text(encoding="utf-8")
    return set(re.findall(r'"(\w+)"', re.search(r"RESERVED_NAMES :: string\.\[(.*?)\];", text, re.S)[1]))


def holds(condition, system):
    """Whether an `#if` condition made of `OS == .X`, `||`, `&&`, `!` and parentheses holds for `system`.

    >>> holds('OS == .WINDOWS || OS == .LINUX', 'linux'), holds('!(OS == .WINDOWS)', 'windows')
    (True, False)
    """
    text = re.sub(r"OS == (\.\w+)", lambda found: str(found[1] == OS_TAGS[system]), condition)
    text = text.replace("||", " or ").replace("&&", " and ").replace("!", " not ")
    if re.search(r"[^TrueFalsnotad() ]", text):
        raise ValueError(f"unsupported condition: {condition}")
    return bool(eval(text, {"__builtins__": {}}))


def active_lines(text, system):
    """The lines of `text` that `OS == .X` blocks leave for `system`, outside any block as they are.

    A block opens with `#if <condition> {` at the start of a line, may continue with `} else #if <condition> {` and
    `} else {`, and closes with `}` at the start of a line; everything inside is indented.

    >>> list(active_lines('A\\n#if OS == .WINDOWS {\\n    B\\n} else {\\n    C\\n}\\nD', 'linux'))
    ['A', '    C', 'D']
    """
    # Whether an earlier branch of the open block was taken, and whether the current one is.
    taken, active = False, True
    for line in text.splitlines():
        opens = re.match(r"(\} else )?#if (.*) \{$", line)
        if opens:
            if not opens[1]:
                taken = False
            active = not taken and holds(opens[2], system)
            taken = taken or active
        elif line == "} else {":
            active = not taken
        elif line == "}":
            taken, active = False, True
        elif active:
            yield line


def layout_header(declarations, system):
    """C source that asserts every layout `#assert` of `declarations` that applies to `system` (`macos`, `linux`, `windows`).

    >>> print(layout_header('#assert(size_of(A) == 8);\\n#assert(offset_of(A, "_remove") == 4);', 'linux').splitlines()[-2:])
    ['_Static_assert(sizeof(A) == 8, "size_of(A)");', '_Static_assert(offsetof(A, remove) == 4, "offset_of(A, _remove)");']
    """
    reserved = reserved_names()
    lines = ["#include <stddef.h>"]
    for line in active_lines(declarations, system):
        found = ASSERT.search(line)
        if not found:
            continue
        kind, record, member, value = found.groups()
        if kind == "offset_of" and member.startswith("_") and member[1:] in reserved:
            c_member = member[1:]
        else:
            c_member = member
        expression = {"size_of": f"sizeof({record})", "align_of": f"_Alignof({record})",
                      "offset_of": f"offsetof({record}, {c_member})"}[kind]
        label = f"{kind}({record}, {member})" if member else f"{kind}({record})"
        lines.append(f'_Static_assert({expression} == {value}, "{label}");')
    return "\n".join(lines) + "\n"


def write_layout_header(system, path):
    """Writes the layout checks of the committed bindings for `system` to `path`, making its folder."""
    Path(path).parent.mkdir(parents=True, exist_ok=True)
    Path(path).write_text(layout_header(DECLARATIONS.read_text(encoding="utf-8"), system), encoding="utf-8")
