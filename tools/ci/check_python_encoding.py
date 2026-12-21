#!/usr/bin/env python3
"""Fail when Python under tools/ or .github/ reads or writes text with the locale encoding.

Python's default text encoding is the locale's, which is not UTF-8 on every runner (a Windows code page, the
C locale). Every text `open()`, `read_text()`, `write_text()`, `TextIOWrapper` and subprocess in text mode
(`text=True`, `universal_newlines=True`) must pass `encoding=`; a binary `open()` is exempt.

ruff's PLW1514 (ruff.toml) covers the calls whose receiver it can tell is a `Path` or a file; this check
covers the rest by name, whatever the receiver is.

    python3 tools/ci/check_python_encoding.py
"""

import ast
import sys

from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT

FOLDERS = ("tools", ".github")
METHODS = {"read_text", "write_text", "TextIOWrapper"}
TEMPORARY = {"TemporaryFile", "NamedTemporaryFile", "SpooledTemporaryFile"}
SUBPROCESS = {"run", "Popen", "check_output", "check_call", "call"}


def call_name(call):
    """The called name: `open` for `open(...)` and `p.open(...)`, `read_text` for `p.read_text()`."""
    if isinstance(call.func, ast.Attribute):
        return call.func.attr
    if isinstance(call.func, ast.Name):
        return call.func.id
    return None


MODULES = {"tarfile", "gzip", "zipfile", "Image", "os", "webbrowser"}


def opens_text(call):
    """Whether `call` opens a file in text mode.

    `open(path, mode)` and `Path.open(mode)` are text mode unless the mode has a `b`. Any other `.open`
    (`tarfile.open(...)`, `Image.open(...)`, `session.open(path, text)`) is not a file open.
    """
    if isinstance(call.func, ast.Attribute):
        if isinstance(call.func.value, ast.Name) and call.func.value.id in MODULES:
            return False
        modes = call.args[:1]
        if len(call.args) > 1 or (modes and not (isinstance(modes[0], ast.Constant) and isinstance(modes[0].value, str))):
            return False
    else:
        modes = call.args[1:2]
    mode = next((k.value for k in call.keywords if k.arg == "mode"), modes[0] if modes else None)
    return not (isinstance(mode, ast.Constant) and isinstance(mode.value, str) and "b" in mode.value)


def temporary_is_text(call):
    """Whether a temporary file is opened in a text mode; the default mode, `w+b`, is binary."""
    mode = next((k.value for k in call.keywords if k.arg == "mode"), call.args[0] if call.args else None)
    return isinstance(mode, ast.Constant) and isinstance(mode.value, str) and "b" not in mode.value


def is_true(node):
    """Whether `node` is anything but a literal `False` or `None`: a flag like `drive is None` may be true."""
    return not (isinstance(node, ast.Constant) and node.value in (False, None))


def missing_encoding(call):
    """What is wrong with `call` (a description), or None when it names an encoding or is not a text call."""
    name = call_name(call)
    keywords = {k.arg: k.value for k in call.keywords}
    if any(k.arg is None for k in call.keywords) or "encoding" in keywords:
        return None
    if name in METHODS or (name == "open" and opens_text(call)):
        return f"{name}() without encoding="
    if name in TEMPORARY and temporary_is_text(call):
        return f"{name}() in text mode without encoding="
    if name in SUBPROCESS and any(is_true(keywords.get(flag, ast.Constant(False))) for flag in ("text", "universal_newlines")):
        return f"{name}() in text mode without encoding="
    return None


def problems(path, tree):
    """The `path:line: message` lines for the text calls in `tree` that leave the encoding to the locale."""
    return [f"{path}:{c.lineno}: {m}" for c in ast.walk(tree) if isinstance(c, ast.Call) and (m := missing_encoding(c))]


def check(root):
    """All problems in the Python files under `root`'s tools/ and .github/."""
    found = []
    for folder in FOLDERS:
        for path in sorted((root / folder).rglob("*.py")):
            if "corpus" in path.relative_to(root).parts:
                continue
            tree = ast.parse(path.read_text(encoding="utf-8"), filename=str(path))
            found += problems(path.relative_to(root).as_posix(), tree)
    return found


def main():
    found = check(ROOT)
    for line in found:
        print(line)
    if found:
        print(f'{len(found)} call(s) use the locale encoding; pass encoding="utf-8"', file=sys.stderr)
        return 1
    print("Every text read and write passes an encoding.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
