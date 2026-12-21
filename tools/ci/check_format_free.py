#!/usr/bin/env python3
"""Fail when a format module declares a public `free` overload.

A format module under `stdlib/Extensions` is one that defines `free_<module>` (`free_json` in `Json`). It
releases its own types, `Json_Value` included, with that procedure. A module-scope `free` overload hides
Basic's `free(*void)` for every caller that imports the module, so a call meant to release a block can pick
the overload instead. A `free` in `#scope_file` or `#scope_module` is not public and is allowed.

    python3 tools/ci/check_format_free.py
"""

import re
import sys

from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT

EXTENSIONS = ROOT / "stdlib/Extensions"
SKIPPED_FOLDERS = {"tests", "benches", "tools"}
# (module, type) -> why a public `free` stays.
ALLOWED = {
    ("Csv", "Csv_Reader"): "a reader is a resource, not a value",
}

FREE = re.compile(r"^free\s*::\s*(?:inline\s*)?\(\s*\w+\s*:\s*\*?\s*([\w.$]+)")
SCOPE = re.compile(r"^#scope_(export|module|file)\b")


def module_files(folder):
    """The `.jai` files of a module, without its tests, benches and tools."""
    return [p for p in sorted(folder.rglob("*.jai")) if not SKIPPED_FOLDERS & set(p.relative_to(folder).parts)]


def is_format(name, files):
    """Whether the module defines `free_<name>`."""
    defines = re.compile(rf"^free_{re.escape(name.lower())}\s*::", re.M)
    return any(defines.search(p.read_text(encoding="utf-8")) for p in files)


def public_frees(path):
    """`(line, type)` for each `free` overload declared in the public scope of a file."""
    public = True
    found = []
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        scope = SCOPE.match(line)
        if scope:
            public = scope.group(1) == "export"
            continue
        match = FREE.match(line)
        if public and match:
            found.append((number, match.group(1)))
    return found


def problems(root=EXTENSIONS):
    errors = []
    for folder in sorted(p for p in root.iterdir() if p.is_dir()):
        files = module_files(folder)
        if not is_format(folder.name, files):
            continue
        for path in files:
            for number, kind in public_frees(path):
                if (folder.name, kind) in ALLOWED:
                    continue
                errors.append(
                    f"{path.relative_to(root.parent.parent)}:{number}: `free` overload for `{kind}` in a format "
                    f"module; release it with `free_{folder.name.lower()}` and make this a private helper or inline it"
                )
    return errors


def main():
    errors = problems()
    for error in errors:
        print(error, file=sys.stderr)
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
